//! Caderno dos móveis (D8, M5b, parte 2a): o plano das pranchas de cada móvel, com a externa, a
//! interna e o corte de cada trecho e os quadros de peças e de ferragens, numa folha e numa escala
//! automáticas (ou fixas por tipo de vista).
//!
//! Tudo é puro e determinístico: a mesma entrada dá o mesmo plano. As medidas vêm das vistas de
//! marcenaria geradas pelo `gerar_detalhe_de_marcenaria`, com os parâmetros da própria prancha, e o
//! projeto não é clonado para medir. A escala e a folha automáticas estão em [`escolher_automatica`];
//! a folha fixa, em [`folha_fixa`]; o arranjo das vistas numa prancha, em [`pranchas_do_movel`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use modelo::ChaveFerragem;
use modelo::{
    Ajuste, Ambiente, BancadaVisual, Canto, Carimbo, Chapa, ConteudoDaMarcenaria, DefinicaoDeVista,
    Desenho2D, Documento2D, DonoDesenho, ESCALAS_NORMALIZADAS, Entidade2D, EscalaDaVista,
    FerragemAplicada, Fitas, Forma2D, FormatoDaPrancha, Id, IdQualquer, ItemFerragem, Janela,
    MargensDaPrancha, Material, Medida, ModeloDoCarimbo, Movel, Origem, PadraoConstrutivo, Papel,
    Prancha, Projeto, Receita, RegraFuracao, TipoDaVista, Transformacao, Trecho, Usinagem, Uuid,
    Veio, VistaProjeto,
};
use serde::{Deserialize, Serialize};

use super::carimbo::{
    AlturaDoCarimbo, DadosDoCarimboDoCaderno, campos_do_caderno_sem_areas, pacote_de_arquitetura,
    registro_dos_campos,
};
use super::nucleo::{
    CAMPO_DO_CADERNO_MOVEIS, CAMPO_MOVEIS_DO_CADERNO, CAMPO_NAO_CABE_FOLHA_FIXA_MOVEIS,
    CAMPO_ORIGEM_CADERNO_MOVEIS, CAMPO_ROTULO_ANTIGO_DO_MOVEL, CAMPO_ROTULO_DO_MOVEL, FnvEscritor,
    NumerosPlanejados, TipoDeCaderno, aplicar_caderno_com_rotulos, caderno_da_prancha,
    numeros_planejados,
};
use super::{
    CARIMBO_PENDENCIA, ConfigDaVista, ETIQUETA_GERADO, EscalaPedida, FASE_PADRAO_CADERNO,
    FaixaDeEscala, FolhaPedida, MAX_CARACTERES_DA_FASE, MOTIVO_QUADRO, Pendencia, PlanoDoCaderno,
    PranchaPlanejada, ResultadoAplicacao, TipoDePendencia, VistaPlanejada, desenhar_tabela_quadro,
    janelas_em_linhas,
};
use crate::exibicao::Exibicao;
use crate::prancha::{OpcoesDaPrancha, parametros_da_prancha};
use crate::vistas::marcenaria::tabela::cortar;
use crate::vistas::movel::caixa_do_movel;
use crate::vistas::{
    AvisoDaVista, CodigoDeAviso, EtiquetasDeComodo, LimitesDaVista, Vista, chapas_com_ficha,
    gerar_detalhe_de_marcenaria, paginas_do_quadro_de_ferragens, paginas_do_quadro_de_pecas,
};

/// O índice dos móveis: a primeira prancha do caderno (e as seguintes, se passa de uma folha).
const NOME_DO_INDICE: &str = "Índice dos móveis";
/// O título dentro do quadro do índice (o " (2)" das seguintes vem depois).
const TITULO_DO_INDICE: &str = "ÍNDICE DOS MÓVEIS";
/// Altura de uma linha do quadro do índice, em mm de papel (a mesma grade do quadro de peças).
const ALTURA_DA_LINHA_DO_INDICE_MM: f64 = 6.0;
/// Altura do texto das células do índice, em mm de papel.
const ALTURA_DO_TEXTO_DO_INDICE_MM: f64 = 2.2;
/// Folga do texto de cada célula até a borda da coluna, em mm de papel (de cada lado, 1,5 mm).
const FOLGA_DA_CELULA_DO_INDICE_MM: f64 = 3.0;
/// Colunas do índice (nome, largura em mm de papel). A soma é 320 mm; numa folha pequena, todas
/// encolhem pelo mesmo fator (ver [`desenhar_indice`]).
const COLUNAS_DO_INDICE: [(&str, f64); 5] = [
    ("Nº", 24.0),
    ("Móvel", 110.0),
    ("Ambiente", 80.0),
    ("L x A x P (mm)", 56.0),
    ("Folhas", 50.0),
];
/// A primeira semente de ids das entidades do índice; cada prancha do índice usa 0x1_0000 a mais.
const SEMENTE_DO_INDICE: u128 = 0x0D85_0000_0001;
/// A posição da coluna "Folhas" em `COLUNAS_DO_INDICE`.
const COLUNA_DAS_FOLHAS: usize = 4;
/// Quantos móveis cabem numa chave do registro (`MOVEIS_DO_CADERNO`, `MOVEIS_DO_CADERNO_2`...): 36 entradas de
/// 54 caracteres (uuid, dois pontos, digital, vírgula), 1.943 caracteres, abaixo de 2.000 (M5b, correções 1a).
const MAX_MOVEIS_NO_REGISTRO: usize = 36;
/// Quantas chaves do registro cabem numa prancha (revisão 1, parte B, item 7): o registro que passa de 36
/// continua na mesma prancha, em chaves numeradas. Com isso, cada prancha leva no máximo 288 móveis.
const MAX_CHAVES_DO_REGISTRO: usize = 8;
const CAPACIDADE_DO_REGISTRO: usize = MAX_CHAVES_DO_REGISTRO * MAX_MOVEIS_NO_REGISTRO;
/// Tolerância, em mm de papel, para a vista passar da janela de uma prancha editada à mão (M5b, correções 1a).
const TOLERANCIA_DA_JANELA_MM: f64 = 0.05;

/// Versão do desenho das vistas dos móveis (M5b, correções 4, item 6). Entra na impressão digital: subir quando uma
/// versão do programa mudar o que as vistas dos móveis desenham. Então todo móvel fica "mudou" até gerar de novo.
const VERSAO_DO_DESENHO: u32 = 1;
/// Faixa da escala da ficha de peça (D8, M7b): de 1:5 a 1:10, própria dela. `opcoes.faixa` não vale para a ficha.
const FAIXA_DA_FICHA: FaixaDeEscala = FaixaDeEscala { teto: 5, piso: 10 };
/// Teto do nome do móvel no rótulo da prancha (em caracteres).
const MAX_CARACTERES_DO_NOME: usize = 100;
/// Quantos avisos o plano leva; o resto fica só na conta (`PlanoDoCadernoDosMoveis::avisos_omitidos`).
const TETO_DE_AVISOS: usize = 200;

// ---------------------------------------------------------------------------------------
// Opções e persistência (`<config>/AxiordosArq/caderno-moveis.json`)
// ---------------------------------------------------------------------------------------

/// Escala e folha de cada tipo de vista dos móveis. A escala dos dois quadros é ignorada (eles são
/// sempre 1:1); a folha vale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VistasDosMoveis {
    pub externa: ConfigDaVista,
    pub interna: ConfigDaVista,
    pub corte: ConfigDaVista,
    pub quadro_de_pecas: ConfigDaVista,
    pub quadro_de_ferragens: ConfigDaVista,
    /// A ficha de cada peça com usinagem (D8, M7b). A escala automática dela é a da própria ficha (ver `FAIXA_DA_FICHA`).
    pub ficha_de_peca: ConfigDaVista,
}

/// As opções do caderno dos móveis. Padrões: escala automática entre 1:10 e 1:25; folhas A3, A2 e A1
/// em paisagem; todas as vistas e o índice incluídos; fase "Projeto Executivo".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpcoesDoCadernoDosMoveis {
    pub vistas: VistasDosMoveis,
    /// Faixa da escala automática (teto = a maior escala, piso = a menor).
    pub faixa: FaixaDeEscala,
    /// Folhas do caderno dos móveis. Vazia = a padrão.
    pub folhas: Vec<FormatoDaPrancha>,
    pub incluir_indice: bool,
    pub incluir_externa: bool,
    pub incluir_interna: bool,
    pub incluir_corte: bool,
    pub incluir_quadro_de_pecas: bool,
    pub incluir_quadro_de_ferragens: bool,
    /// Uma ficha por peça com furo, rasgo, rebaixo ou recorte (D8, M7b). Desligada por padrão.
    pub incluir_ficha_de_peca: bool,
    /// A fase que o carimbo de cada prancha leva (`FASE`).
    pub fase: String,
    /// Avisos de quando o arquivo foi lido (não são gravados).
    #[serde(skip)]
    pub avisos_de_carga: Vec<String>,
}

impl Default for OpcoesDoCadernoDosMoveis {
    fn default() -> Self {
        OpcoesDoCadernoDosMoveis {
            vistas: VistasDosMoveis::default(),
            faixa: faixa_padrao(),
            folhas: folhas_padrao(),
            incluir_indice: true,
            incluir_externa: true,
            incluir_interna: true,
            incluir_corte: true,
            incluir_quadro_de_pecas: true,
            incluir_quadro_de_ferragens: true,
            incluir_ficha_de_peca: false,
            fase: FASE_PADRAO_CADERNO.to_owned(),
            avisos_de_carga: Vec::new(),
        }
    }
}

/// A faixa padrão do caderno dos móveis: de 1:10 a 1:25.
fn faixa_padrao() -> FaixaDeEscala {
    FaixaDeEscala { teto: 10, piso: 25 }
}

/// As folhas padrão: A3, A2 e A1 em paisagem (sem A0).
fn folhas_padrao() -> Vec<FormatoDaPrancha> {
    super::folhas_do_escritorio_padrao()
        .into_iter()
        .take(3)
        .collect()
}

/// Uma faixa é válida se tem teto de pelo menos 1:1, teto não maior que o piso e pelo menos uma escala
/// normalizada dentro dela.
fn faixa_valida(f: FaixaDeEscala) -> bool {
    f.teto >= 1
        && f.teto <= f.piso
        && ESCALAS_NORMALIZADAS
            .iter()
            .any(|&d| f.teto <= d && d <= f.piso)
}

/// Caminho do arquivo de opções do caderno dos móveis dentro da pasta de configuração do usuário.
pub fn caminho_das_opcoes_dos_moveis(dir_config: &Path) -> PathBuf {
    dir_config.join("AxiordosArq").join("caderno-moveis.json")
}

/// Carrega as opções do caderno dos móveis. Sem arquivo, dão as padrão. Lê campo a campo: um campo
/// inválido volta ao padrão, com aviso em `avisos_de_carga`, e os demais ficam. Só dá erro o JSON mal
/// formado ou um arquivo que não é um objeto.
pub fn carregar_opcoes_dos_moveis(caminho: &Path) -> Result<OpcoesDoCadernoDosMoveis, String> {
    if !caminho.exists() {
        return Ok(OpcoesDoCadernoDosMoveis::default());
    }
    let texto = std::fs::read_to_string(caminho)
        .map_err(|e| format!("Não foi possível ler opções do caderno dos móveis: {e}"))?;
    let valor: serde_json::Value = serde_json::from_str(&texto)
        .map_err(|e| format!("JSON inválido em opções do caderno dos móveis: {e}"))?;
    let Some(objeto) = valor.as_object() else {
        return Err(
            "JSON inválido em opções do caderno dos móveis: o arquivo não é um objeto.".to_owned(),
        );
    };
    let padrao = OpcoesDoCadernoDosMoveis::default();
    let mut avisos = Vec::new();
    let vistas = objeto
        .get("vistas")
        .map_or(padrao.vistas, |v| ler_vistas(v, &mut avisos));
    let faixa = objeto
        .get("faixa")
        .map_or(padrao.faixa, |v| ler_faixa(v, &mut avisos));
    let folhas = objeto
        .get("folhas")
        .map_or(padrao.folhas.clone(), |v| ler_folhas(v, &mut avisos));
    let fase = ler_fase(objeto, &mut avisos);
    let opcoes = OpcoesDoCadernoDosMoveis {
        vistas,
        faixa,
        folhas,
        incluir_indice: ler_bool(objeto, "incluir_indice", padrao.incluir_indice, &mut avisos),
        incluir_externa: ler_bool(
            objeto,
            "incluir_externa",
            padrao.incluir_externa,
            &mut avisos,
        ),
        incluir_interna: ler_bool(
            objeto,
            "incluir_interna",
            padrao.incluir_interna,
            &mut avisos,
        ),
        incluir_corte: ler_bool(objeto, "incluir_corte", padrao.incluir_corte, &mut avisos),
        incluir_quadro_de_pecas: ler_bool(
            objeto,
            "incluir_quadro_de_pecas",
            padrao.incluir_quadro_de_pecas,
            &mut avisos,
        ),
        incluir_quadro_de_ferragens: ler_bool(
            objeto,
            "incluir_quadro_de_ferragens",
            padrao.incluir_quadro_de_ferragens,
            &mut avisos,
        ),
        incluir_ficha_de_peca: ler_bool(
            objeto,
            "incluir_ficha_de_peca",
            padrao.incluir_ficha_de_peca,
            &mut avisos,
        ),
        fase,
        avisos_de_carga: avisos,
    };
    Ok(opcoes)
}

fn ler_vistas(valor: &serde_json::Value, avisos: &mut Vec<String>) -> VistasDosMoveis {
    let Some(objeto) = valor.as_object() else {
        avisos.push(
            "O campo \"vistas\" do caderno-moveis.json não é um objeto: voltou ao padrão (tudo automático)."
                .to_owned(),
        );
        return VistasDosMoveis::default();
    };
    VistasDosMoveis {
        externa: ler_config(objeto, "externa", avisos),
        interna: ler_config(objeto, "interna", avisos),
        corte: ler_config(objeto, "corte", avisos),
        quadro_de_pecas: ler_config(objeto, "quadro_de_pecas", avisos),
        quadro_de_ferragens: ler_config(objeto, "quadro_de_ferragens", avisos),
        ficha_de_peca: ler_config(objeto, "ficha_de_peca", avisos),
    }
}

fn ler_config(
    objeto: &serde_json::Map<String, serde_json::Value>,
    nome: &str,
    avisos: &mut Vec<String>,
) -> ConfigDaVista {
    match objeto.get(nome) {
        None => ConfigDaVista::default(),
        Some(valor) => serde_json::from_value::<ConfigDaVista>(valor.clone()).unwrap_or_else(|_| {
            avisos.push(format!(
                "A configuração de \"{nome}\" no caderno-moveis.json é inválida: voltou ao automático."
            ));
            ConfigDaVista::default()
        }),
    }
}

fn ler_faixa(valor: &serde_json::Value, avisos: &mut Vec<String>) -> FaixaDeEscala {
    match serde_json::from_value::<FaixaDeEscala>(valor.clone()) {
        Ok(f) if faixa_valida(f) => f,
        _ => {
            avisos.push(
                "A faixa de escala do caderno-moveis.json é inválida (zero, teto maior que o piso, ou sem escala normalizada dentro): voltou ao padrão (de 1:10 a 1:25)."
                    .to_owned(),
            );
            faixa_padrao()
        }
    }
}

fn ler_folhas(valor: &serde_json::Value, avisos: &mut Vec<String>) -> Vec<FormatoDaPrancha> {
    serde_json::from_value::<Vec<FormatoDaPrancha>>(valor.clone()).unwrap_or_else(|_| {
        avisos.push(
            "A lista de folhas do caderno-moveis.json é inválida: voltou à padrão (A3, A2 e A1)."
                .to_owned(),
        );
        folhas_padrao()
    })
}

fn ler_bool(
    objeto: &serde_json::Map<String, serde_json::Value>,
    campo: &str,
    padrao: bool,
    avisos: &mut Vec<String>,
) -> bool {
    match objeto.get(campo) {
        None => padrao,
        Some(valor) => valor.as_bool().unwrap_or_else(|| {
            avisos.push(format!(
                "O campo \"{campo}\" do caderno-moveis.json não é verdadeiro ou falso: voltou ao padrão."
            ));
            padrao
        }),
    }
}

fn ler_fase(
    objeto: &serde_json::Map<String, serde_json::Value>,
    avisos: &mut Vec<String>,
) -> String {
    let Some(valor) = objeto.get("fase") else {
        return FASE_PADRAO_CADERNO.to_owned();
    };
    let texto = valor.as_str().map_or("", str::trim);
    if texto.is_empty()
        || texto.chars().count() > MAX_CARACTERES_DA_FASE
        || texto.chars().any(char::is_control)
    {
        avisos.push(
            "A fase do caderno-moveis.json está vazia, tem caracteres de controle ou é grande demais: voltou ao padrão (Projeto Executivo)."
                .to_owned(),
        );
        return FASE_PADRAO_CADERNO.to_owned();
    }
    texto.to_owned()
}

/// Grava as opções do caderno dos móveis em JSON legível, criando as pastas pais se preciso.
pub fn salvar_opcoes_dos_moveis(
    caminho: &Path,
    opcoes: &OpcoesDoCadernoDosMoveis,
) -> Result<(), String> {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai)
            .map_err(|e| format!("Não foi possível criar pasta de configuração: {e}"))?;
    }
    let json = serde_json::to_string_pretty(opcoes)
        .map_err(|e| format!("Falha ao serializar opções do caderno dos móveis: {e}"))?;
    std::fs::write(caminho, json)
        .map_err(|e| format!("Não foi possível gravar opções do caderno dos móveis: {e}"))
}

// ---------------------------------------------------------------------------------------
// Entrada e saída do plano
// ---------------------------------------------------------------------------------------

/// Quais móveis entram no caderno. `Alguns` com um `Id` que não existe é ignorado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelecaoDeMoveis {
    Todos,
    Alguns(BTreeSet<Id<Movel>>),
}

/// Um móvel do caderno, na ordem dele: o que aparece no índice e nos títulos.
#[derive(Clone, Debug, PartialEq)]
pub struct MovelNoCaderno {
    pub movel: Id<Movel>,
    /// O número do móvel ("A-01"), ou "A DEFINIR" se falta o código do ambiente ou o número.
    pub numero: String,
    pub nome: String,
    pub ambiente: String,
    /// Móvel sem chapa nenhuma: não tem vista nem prancha.
    pub sem_pecas: bool,
    /// Índices das pranchas do móvel em `PlanoDoCaderno::pranchas`.
    pub pranchas: Vec<usize>,
}

/// O plano do caderno dos móveis: o plano do caderno e os móveis, na ordem do caderno.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanoDoCadernoDosMoveis {
    pub plano: PlanoDoCaderno,
    pub moveis: Vec<MovelNoCaderno>,
    /// O rótulo de cada móvel do projeto (de todos, marcado ou não), como o caderno o grava na prancha dele
    /// (`ROTULO_DO_MOVEL`). A aplicação o usa para levar à prancha editada o nome de agora (M5b, correções 4, item 5).
    pub rotulos: BTreeMap<Id<Movel>, String>,
    /// Quantas pranchas do início de `plano.pranchas` são do índice dos móveis (0 sem índice). Elas vêm
    /// antes de todas as de móvel e não têm vistas. A posição é o que vale: o nome não diz nada aqui.
    pub pranchas_de_indice: usize,
    /// Quantos avisos ficaram de fora de `plano.avisos` (o teto é de 200). A mensagem da sessão soma-os
    /// aos que sobram na lista, para dizer o total de verdade.
    pub avisos_omitidos: usize,
}

/// Uma vista do caderno dos móveis que não cabe na folha. Vira pendência (`VistaNaoCabe`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VistaQueNaoCabe {
    /// O móvel da vista; `None` se a vista não existe mais no projeto.
    pub movel: Option<Id<Movel>>,
    pub prancha: String,
    pub vista: String,
    /// Se a escala é fixa (pedida nas opções): a pendência diz a folha e a escala escolhidas.
    pub fixa: bool,
    /// Se a vista é um quadro (1:1): a pendência pede folha maior.
    pub quadro: bool,
    /// Se a folha da vista é fixa (pedida nas opções): a pendência diz a folha escolhida.
    pub folha_fixa: bool,
    /// Se a prancha foi editada à mão: a pendência usa o texto neutro (folha e escala), porque a vista de agora
    /// pode não ser a que o plano desenhou.
    pub editada: bool,
    /// A folha da prancha, no rótulo (A3 paisagem etc.).
    pub folha: String,
    pub escala: Option<u32>,
}

/// A chave de ordem de um móvel: (sem código ou número, código, número, nome em minúsculo).
type ChaveDeOrdem = (bool, u32, u32, String);

/// Ordem do caderno: primeiro os móveis com código de ambiente e número, por código, número e `Id`; depois
/// os que não têm, por nome (minúsculo) e `Id`.
fn ordem_dos_moveis(projeto: &Projeto, selecao: &SelecaoDeMoveis) -> Vec<Id<Movel>> {
    let mut itens: Vec<(ChaveDeOrdem, Id<Movel>)> = projeto
        .moveis()
        .iter()
        .filter(|(id, _)| match selecao {
            SelecaoDeMoveis::Todos => true,
            SelecaoDeMoveis::Alguns(ids) => ids.contains(id),
        })
        .map(|(id, m)| {
            let codigo = projeto
                .ambientes()
                .obter(m.ambiente)
                .map_or(0, |a| a.codigo);
            let numerado = codigo != 0 && m.numero != 0;
            let chave = if numerado {
                (false, codigo, m.numero, m.nome.to_lowercase())
            } else {
                (true, 0, 0, m.nome.to_lowercase())
            };
            (chave, id)
        })
        .collect();
    itens.sort();
    itens.into_iter().map(|(_, id)| id).collect()
}

/// O número do móvel no caderno e se ele é de verdade (com código do ambiente e número).
fn numero_no_caderno(projeto: &Projeto, m: &Movel) -> (String, bool) {
    let codigo = projeto
        .ambientes()
        .obter(m.ambiente)
        .map_or(0, |a| a.codigo);
    if codigo == 0 || m.numero == 0 {
        ("A DEFINIR".to_owned(), false)
    } else {
        (modelo::numero_do_movel(codigo, m.numero), true)
    }
}

/// Os móveis do caderno, na ordem dele, sem as pranchas (`pranchas` vazia): o número, o nome, o ambiente e se o
/// móvel não tem peça. A geração e a tela (M6a) usam esta mesma conta, para não duplicá-la.
pub fn moveis_do_caderno(projeto: &Projeto, selecao: &SelecaoDeMoveis) -> Vec<MovelNoCaderno> {
    ordem_dos_moveis(projeto, selecao)
        .into_iter()
        .filter_map(|movel| {
            let m = projeto.moveis().obter(movel)?;
            let (numero, _) = numero_no_caderno(projeto, m);
            let ambiente = projeto
                .ambientes()
                .obter(m.ambiente)
                .map_or_else(String::new, |a| a.nome.clone());
            Some(MovelNoCaderno {
                movel,
                numero,
                nome: sem_controle(&m.nome),
                ambiente,
                sem_pecas: projeto.chapas_do_movel(movel).next().is_none(),
                pranchas: Vec::new(),
            })
        })
        .collect()
}

/// Uma string sem caractere de controle: cada um vira espaço (um nome com quebra de linha sai numa linha só).
fn sem_controle(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// O rótulo-base de um móvel: "{número} {nome}", com o nome sem controle e cortado em 100 caracteres.
fn rotulo_base(projeto: &Projeto, m: &Movel) -> String {
    let (numero, _) = numero_no_caderno(projeto, m);
    let nome: String = sem_controle(&m.nome)
        .chars()
        .take(MAX_CARACTERES_DO_NOME)
        .collect();
    format!("{numero} {nome}")
}

/// Se o rótulo-base termina em " (n)" e a parte de antes é também um rótulo de outro móvel (o rótulo-base, ou um
/// que já ganhou " #2"), o móvel ganha " #2" desde o começo: senão a folha 2 de um se confunde com o outro (M5b,
/// correções 1a e 2).
fn e_confuso(base: &str, bases: &BTreeSet<String>) -> bool {
    let Some(inicio) = base.rfind(" (") else {
        return false;
    };
    let Some(numero) = base[inicio + 2..].strip_suffix(')') else {
        return false;
    };
    !numero.is_empty()
        && numero.chars().all(|c| c.is_ascii_digit())
        && bases.contains(&base[..inicio])
}

/// O rótulo de cada móvel do projeto, na ordem do caderno. O nome é único entre TODOS os móveis do projeto, não só
/// entre os da seleção: desmarcar um móvel não muda o nome de outro. Repetido, ganha " #2", " #3"... até ser único
/// (M5b, correções 1a). Todo rótulo começa por "A-01" ou "A DEFINIR", então nunca bate com o nome de uma prancha de
/// índice (M5b, correções 4, item 4): por isso não entram aqui os nomes das pranchas.
fn rotulos_de_todos(projeto: &Projeto) -> BTreeMap<Id<Movel>, String> {
    let bases: Vec<(Id<Movel>, String)> = ordem_dos_moveis(projeto, &SelecaoDeMoveis::Todos)
        .into_iter()
        .filter_map(|id| {
            projeto
                .moveis()
                .obter(id)
                .map(|m| (id, rotulo_base(projeto, m)))
        })
        .collect();
    // Os rótulos já dados (os-base e os que ganharam " #k", na ordem): a checagem de " (n)" olha os dois.
    let mut conjunto: BTreeSet<String> = bases.iter().map(|(_, b)| b.clone()).collect();
    let mut usados: BTreeSet<String> = BTreeSet::new();
    let mut rotulos = BTreeMap::new();
    for (id, base) in &bases {
        let mut k: u32 = if e_confuso(base, &conjunto) { 2 } else { 1 };
        loop {
            let candidato = if k == 1 {
                base.clone()
            } else {
                format!("{base} #{k}")
            };
            if usados.insert(candidato.clone()) {
                conjunto.insert(candidato.clone());
                rotulos.insert(*id, candidato);
                break;
            }
            k += 1;
        }
    }
    rotulos
}

// ---------------------------------------------------------------------------------------
// Impressão digital dos móveis (M5b, correções 1a): o que o caderno conferiu
// ---------------------------------------------------------------------------------------

/// As chapas e as ferragens de cada móvel, lidas numa passada pelas tabelas (para a digital de muitos móveis).
struct PecasPorMovel<'a> {
    chapas: BTreeMap<Id<Movel>, Vec<(Id<Chapa>, &'a Chapa)>>,
    ferragens: BTreeMap<Id<Movel>, Vec<(Id<FerragemAplicada>, &'a FerragemAplicada)>>,
}

impl<'a> PecasPorMovel<'a> {
    fn de(projeto: &'a Projeto) -> Self {
        let vista = projeto.vista();
        let mut chapas: BTreeMap<Id<Movel>, Vec<(Id<Chapa>, &'a Chapa)>> = BTreeMap::new();
        for (id, c) in vista.chapas().iter() {
            chapas.entry(c.movel).or_default().push((id, c));
        }
        let mut ferragens: BTreeMap<Id<Movel>, Vec<(Id<FerragemAplicada>, &'a FerragemAplicada)>> =
            BTreeMap::new();
        for (id, f) in vista.ferragens().iter() {
            ferragens.entry(f.movel).or_default().push((id, f));
        }
        PecasPorMovel { chapas, ferragens }
    }
}

/// O que a digital leva do móvel: os campos de `Movel` que o caderno desenha ou os quadros leem. Ficam de fora
/// `posicao`, `encostado_em`, `etiquetas` e `proximo_numero_peca`: mudam sem mudar o desenho.
#[derive(Serialize)]
struct MovelDaDigital<'a> {
    ambiente: Id<Ambiente>,
    nome: &'a str,
    numero: u32,
    receita: Option<ReceitaDaDigital<'a>>,
    ajustes: &'a [Ajuste],
    bancada: Option<&'a BancadaVisual>,
}

impl<'a> MovelDaDigital<'a> {
    fn de(m: &'a Movel) -> Self {
        // Sem `..`: um campo novo de `Movel` obriga a decidir se ele entra na digital.
        let Movel {
            ambiente,
            nome,
            posicao: _,
            receita,
            ajustes,
            encostado_em: _,
            etiquetas: _,
            numero,
            proximo_numero_peca: _,
            bancada,
        } = m;
        MovelDaDigital {
            ambiente: *ambiente,
            nome,
            numero: *numero,
            receita: receita.as_ref().map(ReceitaDaDigital::de),
            ajustes,
            bancada: bancada.as_ref(),
        }
    }
}

/// A receita, pelo que as vistas leem: os trechos, os cantos e o padrão. Ficam de fora `motor` (a versão do
/// motor que gerou as chapas) e `proximo_no` (o contador de nós): mudam sem mudar o desenho.
#[derive(Serialize)]
struct ReceitaDaDigital<'a> {
    trechos: &'a [Trecho],
    cantos: &'a [Canto],
    padrao: &'a PadraoConstrutivo,
}

impl<'a> ReceitaDaDigital<'a> {
    fn de(r: &'a Receita) -> Self {
        // Sem `..`: um campo novo de `Receita` obriga a decidir se ele entra na digital.
        let Receita {
            motor: _,
            trechos,
            cantos,
            padrao,
            proximo_no: _,
        } = r;
        ReceitaDaDigital {
            trechos,
            cantos,
            padrao,
        }
    }
}

/// O ambiente do móvel, pelo que o caderno e os quadros mostram: código e nome.
#[derive(Serialize)]
struct AmbienteDaDigital<'a> {
    codigo: u32,
    nome: &'a str,
}

/// Uma chapa pelo que o caderno e os quadros leem: tudo o que `Chapa` tem, menos as etiquetas (que não desenham).
#[derive(Serialize)]
struct ChapaDaDigital<'a> {
    id: Id<Chapa>,
    movel: Id<Movel>,
    nome: &'a Option<String>,
    origem: &'a Origem,
    papel: &'a Papel,
    comprimento: Medida,
    largura: Medida,
    espessura: Medida,
    material: Id<Material>,
    veio: &'a Veio,
    fitas: &'a Fitas,
    usinagens: &'a [Usinagem],
    posicao: &'a Transformacao,
    numero: u32,
}

impl<'a> ChapaDaDigital<'a> {
    fn de(id: Id<Chapa>, c: &'a Chapa) -> Self {
        // Sem `..`: um campo novo de `Chapa` obriga a decidir se ele entra na digital.
        let Chapa {
            movel,
            nome,
            origem,
            papel,
            comprimento,
            largura,
            espessura,
            material,
            veio,
            fitas,
            usinagens,
            posicao,
            etiquetas: _,
            numero,
        } = c;
        ChapaDaDigital {
            id,
            movel: *movel,
            nome,
            origem,
            papel,
            comprimento: *comprimento,
            largura: *largura,
            espessura: *espessura,
            material: *material,
            veio,
            fitas,
            usinagens,
            posicao,
            numero: *numero,
        }
    }
}

/// Uma ferragem aplicada pelo que o caderno e os quadros leem: tudo o que `FerragemAplicada` tem, menos as
/// etiquetas.
#[derive(Serialize)]
struct FerragemDaDigital<'a> {
    id: Id<FerragemAplicada>,
    movel: Id<Movel>,
    item: Id<ItemFerragem>,
    origem: &'a Origem<ChaveFerragem>,
    chapas: &'a [Id<Chapa>],
    posicao: Medida,
    afastamento: Option<Medida>,
    comprimento_nominal: Option<Medida>,
}

impl<'a> FerragemDaDigital<'a> {
    fn de(id: Id<FerragemAplicada>, f: &'a FerragemAplicada) -> Self {
        // Sem `..`: um campo novo de `FerragemAplicada` obriga a decidir se ele entra na digital.
        let FerragemAplicada {
            movel,
            item,
            origem,
            chapas,
            posicao,
            afastamento,
            comprimento_nominal,
            etiquetas: _,
        } = f;
        FerragemDaDigital {
            id,
            movel: *movel,
            item: *item,
            origem,
            chapas,
            posicao: *posicao,
            afastamento: *afastamento,
            comprimento_nominal: *comprimento_nominal,
        }
    }
}

/// O material que uma chapa ou fita cita, pelo que os quadros leem. Sem `Some`, o material sumiu do projeto.
#[derive(Serialize)]
struct MaterialDaDigital<'a> {
    id: Id<Material>,
    codigo: Option<&'a str>,
    nome: Option<&'a str>,
    espessura_um: Option<i32>,
}

/// A regra do tubo de cabideiro que as vistas leem (largura, altura da seção e desconto do comprimento).
#[derive(Serialize)]
struct TuboDaDigital {
    largura_secao: Medida,
    altura_secao: Medida,
    comprimento_desconto: Medida,
}

/// O item de ferragem que uma ferragem aplicada cita, pelo que os quadros e as vistas leem.
#[derive(Serialize)]
struct ItemDaDigital<'a> {
    id: Id<ItemFerragem>,
    codigo: Option<&'a str>,
    nome: Option<&'a str>,
    tipo: Option<&'a str>,
    tubo: Option<TuboDaDigital>,
    /// Se a regra é suporte de cabideiro (a vista de cabideiro a lê); as outras regras entram como "outra".
    suporte_cabideiro: bool,
}

/// A digital de um móvel, serializada direto (sem montar uma árvore de valores): o móvel, o ambiente, as chapas
/// e as ferragens por inteiro (sem etiquetas), e os materiais e itens que elas citam.
#[derive(Serialize)]
struct DigitalDoMovel<'a> {
    /// A versão do desenho (ver [`VERSAO_DO_DESENHO`]): a digital de uma versão não confere com a da outra.
    versao: u32,
    movel: Option<MovelDaDigital<'a>>,
    ambiente: Option<AmbienteDaDigital<'a>>,
    chapas: Vec<ChapaDaDigital<'a>>,
    ferragens: Vec<FerragemDaDigital<'a>>,
    materiais: Vec<MaterialDaDigital<'a>>,
    itens: Vec<ItemDaDigital<'a>>,
}

/// A impressão digital de um móvel: o que o caderno desenha dele. Entram o móvel sem a posição, o encosto, as
/// etiquetas e o próximo número de peça (o que muda sem mudar o desenho); a receita sem o motor e o próximo nó;
/// o ambiente (código e nome); as chapas e as ferragens por inteiro, sem as etiquetas, em ordem de identificador;
/// os materiais das fitas e das arestas de recorte; e os itens de catálogo que as ferragens citam, com a regra do
/// tubo de cabideiro e se a regra é suporte de cabideiro, que as vistas leem. A furação entra de propósito (decisão
/// 31): a ficha de peça a mostra. A versão do desenho também entra (ver [`VERSAO_DO_DESENHO`]). Se qualquer uma
/// dessas coisas muda, a digital muda. Escrita direto no FNV, sem o texto.
fn digital_com_versao(
    projeto: &Projeto,
    pecas: &PecasPorMovel<'_>,
    movel: Id<Movel>,
    versao: u32,
) -> String {
    let vista = projeto.vista();
    let m = vista.moveis().obter(movel);
    let ambiente = m
        .and_then(|m| vista.ambientes().obter(m.ambiente))
        .map(|a| AmbienteDaDigital {
            codigo: a.codigo,
            nome: &a.nome,
        });

    let chapas: &[(Id<Chapa>, &Chapa)] = pecas.chapas.get(&movel).map_or(&[], Vec::as_slice);
    let ferragens: &[(Id<FerragemAplicada>, &FerragemAplicada)] =
        pecas.ferragens.get(&movel).map_or(&[], Vec::as_slice);
    let mut materiais: BTreeSet<Id<Material>> = BTreeSet::new();
    for (_, c) in chapas {
        materiais.insert(c.material);
        materiais.extend(c.fitas.iter().filter_map(|(_, m)| m));
        // As fitas das arestas que os recortes criam também saem no quadro: a aresta cita o material.
        materiais.extend(c.arestas_de_recorte().into_iter().filter_map(|(_, _, m)| m));
    }
    let itens: BTreeSet<Id<ItemFerragem>> = ferragens.iter().map(|(_, f)| f.item).collect();

    let materiais: Vec<MaterialDaDigital> = materiais
        .into_iter()
        .map(|id| match vista.materiais().obter(id) {
            Some(m) => MaterialDaDigital {
                id,
                codigo: Some(&m.codigo),
                nome: Some(&m.nome),
                espessura_um: m.espessura().map(|e| e.um()),
            },
            None => MaterialDaDigital {
                id,
                codigo: None,
                nome: None,
                espessura_um: None,
            },
        })
        .collect();
    let itens: Vec<ItemDaDigital> = itens
        .into_iter()
        .map(|id| match vista.itens_ferragem().obter(id) {
            Some(i) => ItemDaDigital {
                id,
                codigo: Some(&i.codigo),
                nome: Some(&i.nome),
                tipo: Some(&i.tipo),
                tubo: match &i.regra {
                    RegraFuracao::TuboCabideiro(r) => Some(TuboDaDigital {
                        largura_secao: r.largura_secao,
                        altura_secao: r.altura_secao,
                        comprimento_desconto: r.comprimento_desconto,
                    }),
                    _ => None,
                },
                suporte_cabideiro: matches!(i.regra, RegraFuracao::SuporteCabideiro(_)),
            },
            None => ItemDaDigital {
                id,
                codigo: None,
                nome: None,
                tipo: None,
                tubo: None,
                suporte_cabideiro: false,
            },
        })
        .collect();

    let digital = DigitalDoMovel {
        versao,
        movel: m.map(MovelDaDigital::de),
        ambiente,
        chapas: chapas
            .iter()
            .map(|(id, c)| ChapaDaDigital::de(*id, c))
            .collect(),
        ferragens: ferragens
            .iter()
            .map(|(id, f)| FerragemDaDigital::de(*id, f))
            .collect(),
        materiais,
        itens,
    };
    let mut escritor = FnvEscritor::novo();
    // O escritor não recusa bytes, e nenhum campo tem chave que não seja texto: a conta não falha. Se falhasse,
    // o que saiu até ali continuaria sendo uma digital determinística.
    let _ = serde_json::to_writer(&mut escritor, &digital);
    format!("{:016x}", escritor.valor())
}

/// As impressões digitais de `ids`, com as chapas e as ferragens de todo o projeto lidas numa passada só.
fn digitais_dos_moveis(projeto: &Projeto, ids: &[Id<Movel>]) -> BTreeMap<Id<Movel>, String> {
    let pecas = PecasPorMovel::de(projeto);
    ids.iter()
        .map(|id| {
            (
                *id,
                digital_com_versao(projeto, &pecas, *id, VERSAO_DO_DESENHO),
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Índice dos móveis (D8, M5b, parte 2c): uma linha por móvel, em pranchas da menor folha
// ---------------------------------------------------------------------------------------

/// O nome da prancha `k` do índice: "Índice dos móveis", depois "Índice dos móveis (2)", "(3)"...
fn nome_da_prancha_do_indice(k: usize) -> String {
    if k == 0 {
        NOME_DO_INDICE.to_owned()
    } else {
        format!("{NOME_DO_INDICE} ({})", k + 1)
    }
}

/// Quantas linhas de móvel cabem numa prancha do índice na folha `folha`, com a reserva de carimbo
/// `reserva`: a altura útil, menos 5 mm de folga em cima e embaixo e o carimbo, em linhas de 6 mm, menos
/// duas (título e cabeçalho). Pelo menos uma.
fn linhas_por_folha(folha: &FormatoDaPrancha, reserva: AlturaDoCarimbo) -> usize {
    let (_, alt) = folha.dimensoes();
    let m = MargensDaPrancha::nbr_10068(folha);
    let util = alt - m.superior - 5.0 - (m.inferior + reserva.para_folha(folha) + 5.0);
    let linhas = ((util / ALTURA_DA_LINHA_DO_INDICE_MM + 1e-9).floor() - 2.0).max(1.0);
    linhas as usize
}

/// Um número em texto de mm, com 1 casa só se ela existe: "600", "535,8". Arredonda a 0,1 mm.
fn medida_em_texto(mm: f64) -> String {
    let texto = format!("{:.1}", (mm * 10.0).round() / 10.0);
    texto.strip_suffix(".0").unwrap_or(&texto).replace('.', ",")
}

/// "L x A x P" do móvel em mm, como a vista externa mede: L é X, A é Z (altura) e P é Y. "-" sem caixa.
fn lxap_do_movel(projeto: &Projeto, movel: Id<Movel>) -> String {
    let Some(c) = caixa_do_movel(projeto, movel) else {
        return "-".to_owned();
    };
    let (l, a, p) = (
        c.max[0] - c.min[0],
        c.max[2] - c.min[2],
        c.max[1] - c.min[1],
    );
    format!(
        "{} x {} x {}",
        medida_em_texto(l),
        medida_em_texto(a),
        medida_em_texto(p)
    )
}

/// O número M-n de cada prancha do plano (por posição no plano): 1 + quantos números de (as que entram
/// e as que ficam do caderno) são menores que o dela. Mesma conta do rótulo "M-01 de N" do carimbo.
fn m_das_pranchas(numeros: &NumerosPlanejados) -> Vec<usize> {
    let mut todos: Vec<u32> = numeros
        .das_pranchas
        .iter()
        .chain(numeros.preservadas_do_caderno.iter())
        .copied()
        .collect();
    todos.sort_unstable();
    numeros
        .das_pranchas
        .iter()
        .map(|n| 1 + todos.partition_point(|x| x < n))
        .collect()
}

/// As folhas do móvel no índice: "M-02 a M-04" para as consecutivas, "M-02, M-05 a M-07" com furo.
/// "sem peças" se o móvel não tem chapa; "-" se tem peça e nenhuma prancha.
fn texto_das_folhas(movel: &MovelNoCaderno, m_da_prancha: &[usize]) -> String {
    if movel.sem_pecas {
        return "sem peças".to_owned();
    }
    let mut ns: Vec<usize> = movel
        .pranchas
        .iter()
        .filter_map(|&k| m_da_prancha.get(k).copied())
        .collect();
    ns.sort_unstable();
    ns.dedup();
    if ns.is_empty() {
        return "-".to_owned();
    }
    let mut grupos: Vec<(usize, usize)> = Vec::new();
    for n in ns {
        match grupos.last_mut() {
            Some((_, fim)) if *fim + 1 == n => *fim = n,
            _ => grupos.push((n, n)),
        }
    }
    grupos
        .iter()
        .map(|&(a, b)| {
            if a == b {
                format!("M-{a:02}")
            } else {
                format!("M-{a:02} a M-{b:02}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// As colunas do índice na folha, com a largura de cada uma (mm de papel). Se a soma não cabe na largura
/// útil menos 10 mm (folha pequena, em pé), todas encolhem pelo mesmo fator. A altura não muda.
fn colunas_do_indice(folha: &FormatoDaPrancha) -> Vec<(&'static str, f64)> {
    let (larg, _) = folha.dimensoes();
    let margens = MargensDaPrancha::nbr_10068(folha);
    let soma: f64 = COLUNAS_DO_INDICE.iter().map(|(_, w)| w).sum();
    let util = larg - margens.esquerda - margens.direita - 10.0;
    let fator = if util < soma {
        (util / soma).max(0.0)
    } else {
        1.0
    };
    COLUNAS_DO_INDICE
        .iter()
        .map(|(nome, w)| (*nome, w * fator))
        .collect()
}

/// As entidades de cada prancha do índice, na ordem delas (uma lista por prancha). Calculadas antes da
/// aplicação: as colunas, o corte e os números M-n saem do plano e do projeto de agora, pela mesma conta
/// que a aplicação usa (`numeros_planejados`). Sem índice, lista vazia.
fn desenhar_indice(projeto: &Projeto, plano: &PlanoDoCadernoDosMoveis) -> Vec<Vec<Entidade2D>> {
    let Some(folha) = plano.plano.pranchas.first().map(|p| p.formato) else {
        return Vec::new();
    };
    if plano.pranchas_de_indice == 0 {
        return Vec::new();
    }
    let reserva = super::reserva_do_caderno(TipoDeCaderno::Marcenaria, &plano.plano.carimbo);
    let linhas = linhas_por_folha(&folha, reserva);
    let numeros = numeros_planejados(projeto.vista(), TipoDeCaderno::Marcenaria, &plano.plano);
    let m_da_prancha = m_das_pranchas(&numeros);

    let (_, alt) = folha.dimensoes();
    let margens = MargensDaPrancha::nbr_10068(&folha);
    let colunas = colunas_do_indice(&folha);
    // A origem: 5 mm da borda esquerda e 5 mm abaixo do topo da área útil.
    let origem = (margens.esquerda + 5.0, alt - margens.superior - 5.0);

    let mut saida = Vec::with_capacity(plano.pranchas_de_indice);
    for (k, pagina) in plano
        .moveis
        .chunks(linhas)
        .take(plano.pranchas_de_indice)
        .enumerate()
    {
        let linhas_da_tabela: Vec<Vec<String>> = pagina
            .iter()
            .map(|m| {
                let celulas = [
                    m.numero.clone(),
                    m.nome.clone(),
                    m.ambiente.clone(),
                    lxap_do_movel(projeto, m.movel),
                    texto_das_folhas(m, &m_da_prancha),
                ];
                celulas
                    .into_iter()
                    .zip(&colunas)
                    .map(|(texto, (_, largura))| {
                        cortar(
                            &texto,
                            ALTURA_DO_TEXTO_DO_INDICE_MM,
                            largura - FOLGA_DA_CELULA_DO_INDICE_MM,
                        )
                        .0
                    })
                    .collect()
            })
            .collect();
        let titulo = if k == 0 {
            TITULO_DO_INDICE.to_owned()
        } else {
            format!("{TITULO_DO_INDICE} ({})", k + 1)
        };
        let mut doc = Documento2D::default();
        let mut seq = SEMENTE_DO_INDICE + (k as u128) * 0x1_0000;
        desenhar_tabela_quadro(
            &mut doc,
            &mut seq,
            &titulo,
            &colunas,
            &linhas_da_tabela,
            origem,
            1.0,
        );
        saida.push(doc.modelo);
    }
    saida
}

// ---------------------------------------------------------------------------------------
// Medidas e escolha de escala e folha
// ---------------------------------------------------------------------------------------

/// O modo de escala de uma vista candidata: automática (a escala comum do móvel) ou fixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modo {
    Automatica,
    Fixa(u32),
    /// A ficha de peça com escala automática: a escala e a folha são só dela (`FAIXA_DA_FICHA`), e ela não
    /// entra nas escolhas do móvel.
    Propria,
}

/// Uma vista que o móvel pode levar (antes da escolha de escala e folha).
struct Candidata {
    conteudo: ConteudoDaMarcenaria,
    nome: String,
    modo: Modo,
    folha_cfg: FolhaPedida,
}

/// Os blocos de arranjo: uma vista sozinha, ou o par interna e corte de um trecho (que se juntam só
/// se cabem numa prancha vazia).
enum Grupo {
    Sozinha(usize),
    Par(usize, usize),
}

/// Uma vista escolhida: a escala, a folha e se cabe nela, com os avisos e os balões da própria vista
/// (a chapa de cada balão), para o aviso do móvel e a peça sem balão.
#[derive(Clone)]
struct Final {
    conteudo: ConteudoDaMarcenaria,
    nome: String,
    den: u32,
    folha: FormatoDaPrancha,
    cabe: bool,
    fixa: bool,
    /// A folha da vista é fixa (pedida nas opções), e não a automática do móvel.
    folha_fixa: bool,
    /// Ficha de escala própria que desceu além de 1:10 (aviso por ficha).
    desceu: bool,
    tamanho: (f64, f64),
    avisos: Vec<AvisoDaVista>,
    baloes: BTreeSet<Uuid>,
}

/// A escala e a folha automáticas de um móvel. `fallback`: nenhuma escala da faixa serve na menor
/// folha em que ela serve, e a escala desceu depois do piso (aviso).
struct Escolha {
    folha: FormatoDaPrancha,
    den: u32,
    fallback: bool,
}

/// Desenha a vista de marcenaria do móvel na escala `den`, com os parâmetros da prancha.
fn desenhar(
    projeto: &Projeto,
    movel: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
    den: u32,
) -> Vista {
    let escala = EscalaDaVista::nova(den).unwrap_or(EscalaDaVista::PADRAO);
    let parametros = parametros_da_prancha(
        escala,
        LimitesDaVista::default(),
        EtiquetasDeComodo::Ambiente,
    );
    gerar_detalhe_de_marcenaria(projeto, movel, conteudo, &parametros)
}

/// O que se mede de uma vista candidata numa escala: a caixa (`None` se a vista está vazia), e os
/// avisos e os balões (a chapa de cada um) da própria vista. Sai de uma única geração do desenho.
#[derive(Clone)]
struct Mensurada {
    caixa: Option<[f64; 4]>,
    avisos: Vec<AvisoDaVista>,
    baloes: BTreeSet<Uuid>,
}

/// As medidas de cada vista candidata de um móvel, por escala, com memória: cada desenho é gerado
/// uma vez, e a caixa, os avisos e os balões saem dessa mesma geração.
struct Medidas<'a> {
    projeto: &'a Projeto,
    movel: Id<Movel>,
    cands: &'a [Candidata],
    memo: BTreeMap<(usize, u32), Mensurada>,
}

impl Medidas<'_> {
    /// A medida da candidata `i` na escala `den`, gerada na primeira vez e guardada.
    fn medir(&mut self, i: usize, den: u32) -> &Mensurada {
        let (projeto, movel, cands) = (self.projeto, self.movel, self.cands);
        self.memo.entry((i, den)).or_insert_with(|| {
            let vista = desenhar(projeto, movel, cands[i].conteudo, den);
            Mensurada {
                caixa: caixa_da_janela(&vista.documento, cands[i].conteudo, den),
                avisos: vista.avisos,
                baloes: vista.origens.values().copied().collect(),
            }
        })
    }

    /// A caixa (mm do modelo) da candidata `i` na escala `den`. `None` se a vista está vazia.
    fn caixa(&mut self, i: usize, den: u32) -> Option<[f64; 4]> {
        self.medir(i, den).caixa
    }
}

/// O tamanho no papel (mm) de uma caixa do modelo na escala `den`.
fn tamanho_de(caixa: [f64; 4], den: u32) -> (f64, f64) {
    let d = f64::from(den);
    ((caixa[2] - caixa[0]) / d, (caixa[3] - caixa[1]) / d)
}

/// Folga, em mm de papel, que a janela de uma vista de desenho deixa em cima e dos lados do desenho.
/// Embaixo, somam-se os 12 mm do título (ver `prancha::titulos`).
const FOLGA_DA_JANELA_MM: f64 = 2.0;
/// Altura, em mm de papel, da faixa de título embaixo da janela de vista (ver `prancha::titulos`).
const ALTURA_DO_TITULO_MM: f64 = 12.0;
/// Espaço, em mm de papel, entre duas vistas de marcenaria na mesma linha. O título fica dentro da
/// janela, então não há espaço de título embaixo (ver [`espacos_da_marcenaria`]).
const ESPACO_ENTRE_VISTAS_DA_MARCENARIA_MM: f64 = 10.0;
/// Folga, em mm de papel, do fundo das janelas acima do topo do carimbo (ver [`espacos_da_marcenaria`]).
const FOLGA_ACIMA_DO_CARIMBO_MM: f64 = 5.0;

/// Os espaços das janelas de marcenaria, para [`janelas_em_linhas`]: `(entre vistas, título embaixo,
/// folga do fundo sobre o carimbo)`, em mm de papel. Como o título está dentro da janela, o de baixo é 0.
pub(super) fn espacos_da_marcenaria() -> (f64, f64, f64) {
    (
        ESPACO_ENTRE_VISTAS_DA_MARCENARIA_MM,
        0.0,
        FOLGA_ACIMA_DO_CARIMBO_MM,
    )
}

/// A caixa do que a vista desenha de verdade (mm do modelo): as primitivas que a exibição monta, com
/// a caixa de cada texto pela largura e altura reais, o alinhamento e o giro. Entram as linhas, as
/// setas e os textos das cotas, e não só os pontos que as definem (a janela tem de caber isto inteiro).
/// `None` se a vista não desenha nada.
pub(super) fn caixa_desenhada(doc: &Documento2D) -> Option<[f64; 4]> {
    let exibicao = Exibicao::montar(doc, &OpcoesDaPrancha::default().exibicao);
    exibicao.limites().map(|(mn, mx)| [mn.x, mn.y, mx.x, mx.y])
}

/// A caixa (mm do modelo) da janela de uma vista de marcenaria na escala `den`: o desenho de
/// [`caixa_desenhada`] com a folga, em mm de papel vezes `den`. Externa, interna, corte e ficha ganham
/// 2 mm em cima, dos lados e 14 embaixo (os 2 mm e os 12 do título). Quadros de peças e de ferragens
/// não ganham nada: a janela é o próprio quadro, que já tem o título na primeira linha.
pub(super) fn caixa_da_janela(
    doc: &Documento2D,
    conteudo: ConteudoDaMarcenaria,
    den: u32,
) -> Option<[f64; 4]> {
    let c = caixa_desenhada(doc)?;
    let d = f64::from(den);
    let (em_cima, lados, embaixo) = match conteudo {
        ConteudoDaMarcenaria::QuadroDePecas { .. }
        | ConteudoDaMarcenaria::QuadroDeFerragens { .. } => (0.0, 0.0, 0.0),
        _ => (
            FOLGA_DA_JANELA_MM,
            FOLGA_DA_JANELA_MM,
            FOLGA_DA_JANELA_MM + ALTURA_DO_TITULO_MM,
        ),
    };
    Some([
        c[0] - lados * d,
        c[1] - embaixo * d,
        c[2] + lados * d,
        c[3] + em_cima * d,
    ])
}

/// Se as vistas de tamanhos `tamanhos` (mm de papel) cabem, arrumadas em linha, na folha `folha` com a
/// reserva de carimbo `reserva`. É a mesma conta de `janelas_em_linhas`, sem folga.
fn cabe_em_linhas(
    folha: &FormatoDaPrancha,
    reserva: AlturaDoCarimbo,
    tamanhos: &[(f64, f64)],
) -> bool {
    let (entre, titulo, folga) = espacos_da_marcenaria();
    janelas_em_linhas(
        folha,
        &MargensDaPrancha::nbr_10068(folha),
        reserva.para_folha(folha),
        tamanhos,
        (entre, titulo, folga),
    )
    .is_some()
}

/// Se a caixa cabe, sozinha, na folha `folha` na escala `den`.
fn cabe_na_folha(
    caixa: [f64; 4],
    den: u32,
    folha: &FormatoDaPrancha,
    reserva: AlturaDoCarimbo,
) -> bool {
    cabe_em_linhas(folha, reserva, &[tamanho_de(caixa, den)])
}

/// Se todas as vistas de escala automática cabem a `den`, cada uma na sua folha (a fixa do tipo, ou
/// `folha`).
fn serve(
    medidas: &mut Medidas<'_>,
    autos: &[usize],
    folha: &FormatoDaPrancha,
    den: u32,
    reserva: AlturaDoCarimbo,
) -> bool {
    autos.iter().all(|&i| {
        let folha_da_vista = match medidas.cands[i].folha_cfg {
            FolhaPedida::Fixa(x) => x,
            FolhaPedida::Automatica => *folha,
        };
        match medidas.caixa(i, den) {
            Some(caixa) => cabe_na_folha(caixa, den, &folha_da_vista, reserva),
            None => true,
        }
    })
}

/// A escala e a folha automáticas do móvel (seção 5 do contrato). Para cada folha, da menor para a
/// maior, e nela cada escala da faixa, da maior (1:10) para a menor: a primeira que serve a todas as
/// vistas de escala automática ganha. Se nenhuma serve, a maior folha com as escalas depois do piso
/// (a primeira que serve), com aviso. Se nem assim, a menor escala e a maior folha: as vistas que não
/// cabem ficam marcadas.
fn escolher_automatica(
    medidas: &mut Medidas<'_>,
    autos: &[usize],
    folhas: &[FormatoDaPrancha],
    faixa: FaixaDeEscala,
    reserva: AlturaDoCarimbo,
) -> Escolha {
    let dens: Vec<u32> = ESCALAS_NORMALIZADAS
        .iter()
        .copied()
        .filter(|d| faixa.teto <= *d && *d <= faixa.piso)
        .collect();
    for folha in folhas {
        for &d in &dens {
            if serve(medidas, autos, folha, d, reserva) {
                return Escolha {
                    folha: *folha,
                    den: d,
                    fallback: false,
                };
            }
        }
    }
    let Some(&maior) = folhas.last() else {
        return Escolha {
            folha: FormatoDaPrancha::A3_PAISAGEM,
            den: faixa.teto,
            fallback: false,
        };
    };
    for d in ESCALAS_NORMALIZADAS
        .iter()
        .copied()
        .filter(|d| *d > faixa.piso)
    {
        if serve(medidas, autos, &maior, d, reserva) {
            return Escolha {
                folha: maior,
                den: d,
                fallback: true,
            };
        }
    }
    let menor = ESCALAS_NORMALIZADAS.last().copied().unwrap_or(faixa.piso);
    Escolha {
        folha: maior,
        den: menor,
        fallback: false,
    }
}

/// A folha de uma vista de escala fixa (ou um quadro, 1:1): a folha fixa do tipo, se há; senão a folha
/// automática do móvel se a vista cabe nela; senão a menor da lista em que cabe; senão a maior, com
/// `cabe` falso ("não cabe").
fn folha_fixa(
    caixa: [f64; 4],
    den: u32,
    cfg: FolhaPedida,
    folha_do_movel: FormatoDaPrancha,
    folhas: &[FormatoDaPrancha],
    reserva: AlturaDoCarimbo,
) -> (FormatoDaPrancha, bool) {
    let cabe = |x: &FormatoDaPrancha| cabe_na_folha(caixa, den, x, reserva);
    if let FolhaPedida::Fixa(x) = cfg {
        return (x, cabe(&x));
    }
    if cabe(&folha_do_movel) {
        return (folha_do_movel, true);
    }
    if let Some(&x) = folhas.iter().find(|x| cabe(x)) {
        return (x, true);
    }
    (folhas.last().copied().unwrap_or(folha_do_movel), false)
}

/// As candidatas do móvel (na ordem do caderno: externa; interna e corte de cada trecho; quadro de
/// peças e de ferragens, página a página) e os grupos de arranjo. Só entram as incluídas nas opções.
fn candidatas_do_movel(
    projeto: &Projeto,
    movel: Id<Movel>,
    rotulo: &str,
    opcoes: &OpcoesDoCadernoDosMoveis,
) -> (Vec<Candidata>, Vec<Grupo>) {
    let mut cands: Vec<Candidata> = Vec::new();
    let mut grupos: Vec<Grupo> = Vec::new();
    let v = &opcoes.vistas;
    let modo = |c: ConfigDaVista| match c.escala {
        EscalaPedida::Automatica => Modo::Automatica,
        EscalaPedida::Fixa(d) => Modo::Fixa(d),
    };
    if opcoes.incluir_externa {
        cands.push(Candidata {
            conteudo: ConteudoDaMarcenaria::Externa,
            nome: format!("{rotulo}: externa"),
            modo: modo(v.externa),
            folha_cfg: v.externa.folha,
        });
        grupos.push(Grupo::Sozinha(cands.len() - 1));
    }
    let trechos = projeto
        .obter(movel)
        .and_then(|m| m.receita.as_ref())
        .map_or(1, |r| r.trechos.len().max(1));
    for t in 0..trechos {
        let trecho = u8::try_from(t).unwrap_or(u8::MAX);
        let sufixo = if trechos > 1 {
            format!(" {}", modelo::nome_do_trecho(t))
        } else {
            String::new()
        };
        let mut indice_interna = None;
        let mut indice_corte = None;
        if opcoes.incluir_interna {
            cands.push(Candidata {
                conteudo: ConteudoDaMarcenaria::Interna { trecho },
                nome: format!("{rotulo}: interna{sufixo}"),
                modo: modo(v.interna),
                folha_cfg: v.interna.folha,
            });
            indice_interna = Some(cands.len() - 1);
        }
        if opcoes.incluir_corte {
            cands.push(Candidata {
                conteudo: ConteudoDaMarcenaria::Corte {
                    trecho,
                    posicao: None,
                },
                nome: format!("{rotulo}: corte{sufixo}"),
                modo: modo(v.corte),
                folha_cfg: v.corte.folha,
            });
            indice_corte = Some(cands.len() - 1);
        }
        match (indice_interna, indice_corte) {
            (Some(a), Some(b)) => grupos.push(Grupo::Par(a, b)),
            (Some(a), None) | (None, Some(a)) => grupos.push(Grupo::Sozinha(a)),
            (None, None) => {}
        }
    }
    if opcoes.incluir_quadro_de_pecas {
        for pagina in 0..paginas_do_quadro_de_pecas(projeto, movel) {
            let nome = if pagina == 0 {
                format!("{rotulo}: peças")
            } else {
                format!("{rotulo}: peças {}", pagina + 1)
            };
            cands.push(Candidata {
                conteudo: ConteudoDaMarcenaria::QuadroDePecas { pagina },
                nome,
                modo: Modo::Fixa(1),
                folha_cfg: v.quadro_de_pecas.folha,
            });
            grupos.push(Grupo::Sozinha(cands.len() - 1));
        }
    }
    if opcoes.incluir_quadro_de_ferragens && projeto.ferragens_do_movel(movel).next().is_some() {
        for pagina in 0..paginas_do_quadro_de_ferragens(projeto, movel) {
            let nome = if pagina == 0 {
                format!("{rotulo}: ferragens")
            } else {
                format!("{rotulo}: ferragens {}", pagina + 1)
            };
            cands.push(Candidata {
                conteudo: ConteudoDaMarcenaria::QuadroDeFerragens { pagina },
                nome,
                modo: Modo::Fixa(1),
                folha_cfg: v.quadro_de_ferragens.folha,
            });
            grupos.push(Grupo::Sozinha(cands.len() - 1));
        }
    }
    if opcoes.incluir_ficha_de_peca {
        // Uma ficha por chapa com usinagem, depois dos quadros. Escala automática: a própria da ficha (`Propria`).
        let modo_da_ficha = match v.ficha_de_peca.escala {
            EscalaPedida::Automatica => Modo::Propria,
            EscalaPedida::Fixa(d) => Modo::Fixa(d),
        };
        let mut sem_numero = 0usize;
        for chapa in chapas_com_ficha(projeto, movel) {
            let numero = projeto.obter(chapa).map_or(0, |c| c.numero);
            let nome = if numero == 0 {
                sem_numero += 1;
                if sem_numero == 1 {
                    format!("{rotulo}: ficha da peça sem número")
                } else {
                    format!("{rotulo}: ficha da peça sem número {sem_numero}")
                }
            } else {
                format!("{rotulo}: ficha da peça {numero}")
            };
            cands.push(Candidata {
                conteudo: ConteudoDaMarcenaria::FichaDePeca { chapa },
                nome,
                modo: modo_da_ficha,
                folha_cfg: v.ficha_de_peca.folha,
            });
            grupos.push(Grupo::Sozinha(cands.len() - 1));
        }
    }
    (cands, grupos)
}

/// As vistas escolhidas de um móvel (`None` onde a vista está vazia e não entra no plano).
fn escolher_vistas(
    medidas: &mut Medidas<'_>,
    cands: &[Candidata],
    escolha: &Escolha,
    folhas: &[FormatoDaPrancha],
    reserva: AlturaDoCarimbo,
) -> Vec<Option<Final>> {
    let mut finais = Vec::with_capacity(cands.len());
    for (i, c) in cands.iter().enumerate() {
        let fin = match c.modo {
            Modo::Propria => {
                // Escala e folha só desta ficha: não mudam as das outras vistas (`autos` não a leva).
                let escolha_da_ficha =
                    escolher_automatica(medidas, &[i], folhas, FAIXA_DA_FICHA, reserva);
                let m = medidas.medir(i, escolha_da_ficha.den).clone();
                m.caixa.map(|caixa| {
                    let folha = match c.folha_cfg {
                        FolhaPedida::Fixa(x) => x,
                        FolhaPedida::Automatica => escolha_da_ficha.folha,
                    };
                    Final {
                        conteudo: c.conteudo,
                        nome: c.nome.clone(),
                        den: escolha_da_ficha.den,
                        folha,
                        cabe: cabe_na_folha(caixa, escolha_da_ficha.den, &folha, reserva),
                        fixa: false,
                        folha_fixa: matches!(c.folha_cfg, FolhaPedida::Fixa(_)),
                        desceu: escolha_da_ficha.fallback,
                        tamanho: tamanho_de(caixa, escolha_da_ficha.den),
                        avisos: m.avisos,
                        baloes: m.baloes,
                    }
                })
            }
            Modo::Automatica => {
                let m = medidas.medir(i, escolha.den).clone();
                m.caixa.map(|caixa| {
                    let folha = match c.folha_cfg {
                        FolhaPedida::Fixa(x) => x,
                        FolhaPedida::Automatica => escolha.folha,
                    };
                    Final {
                        conteudo: c.conteudo,
                        nome: c.nome.clone(),
                        den: escolha.den,
                        folha,
                        cabe: cabe_na_folha(caixa, escolha.den, &folha, reserva),
                        fixa: false,
                        folha_fixa: matches!(c.folha_cfg, FolhaPedida::Fixa(_)),
                        desceu: false,
                        tamanho: tamanho_de(caixa, escolha.den),
                        avisos: m.avisos,
                        baloes: m.baloes,
                    }
                })
            }
            Modo::Fixa(d) => {
                let m = medidas.medir(i, d).clone();
                m.caixa.map(|caixa| {
                    let (folha, cabe) =
                        folha_fixa(caixa, d, c.folha_cfg, escolha.folha, folhas, reserva);
                    Final {
                        conteudo: c.conteudo,
                        nome: c.nome.clone(),
                        den: d,
                        folha,
                        cabe,
                        fixa: true,
                        folha_fixa: matches!(c.folha_cfg, FolhaPedida::Fixa(_)),
                        desceu: false,
                        tamanho: tamanho_de(caixa, d),
                        avisos: m.avisos,
                        baloes: m.baloes,
                    }
                })
            }
        };
        finais.push(fin);
    }
    finais
}

/// Se a vista é de corpo do móvel (externa, interna ou corte): as que mostram as chapas e os balões.
fn e_vista_de_corpo(conteudo: ConteudoDaMarcenaria) -> bool {
    matches!(
        conteudo,
        ConteudoDaMarcenaria::Externa
            | ConteudoDaMarcenaria::Interna { .. }
            | ConteudoDaMarcenaria::Corte { .. }
    )
}

/// Os rótulos das vistas que dizem a mesma coisa, juntos: "externa", "externa e corte", "a, b e c".
fn juntar_e(rotulos: &[String]) -> String {
    match rotulos.split_last() {
        None => String::new(),
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
    }
}

/// As chapas do móvel que não têm balão em nenhuma das vistas de corpo do plano (`baloes`), em ordem de
/// número, com "?" para as sem número, no fim. Até 20 números; o resto vira "e mais N". `None` se todas
/// têm balão.
fn chapas_sem_balao(
    projeto: &Projeto,
    movel: Id<Movel>,
    baloes: &BTreeSet<Uuid>,
) -> Option<String> {
    const MAX_NA_LISTA: usize = 20;
    let mut itens: Vec<(bool, u32, String)> = projeto
        .chapas_do_movel(movel)
        .filter(|(id, _)| !baloes.contains(&id.uuid()))
        .map(|(_, c)| {
            if c.numero == 0 {
                (true, 0, "?".to_owned())
            } else {
                (false, c.numero, c.numero.to_string())
            }
        })
        .collect();
    if itens.is_empty() {
        return None;
    }
    itens.sort();
    let mais = itens.len().saturating_sub(MAX_NA_LISTA);
    let mut lista: Vec<String> = itens
        .into_iter()
        .take(MAX_NA_LISTA)
        .map(|(_, _, t)| t)
        .collect();
    if mais > 0 {
        lista.push(format!("e mais {mais}"));
    }
    Some(lista.join(", "))
}

/// O aviso de um móvel, num só texto: "{rótulo}: externa: ...; corte: ...". As vistas com a mesma mensagem
/// saem juntas ("externa e corte: ..."); `DadoADefinir` não entra (já é pendência). Ao fim, as chapas sem
/// balão em nenhuma externa, interna ou corte do plano ("sem balão em nenhuma vista: 3, 7"), se alguma
/// dessas vistas está no plano. `None` se não há o que dizer.
fn aviso_do_movel(
    projeto: &Projeto,
    movel: Id<Movel>,
    rotulo: &str,
    cands: &[Candidata],
    finais: &[Option<Final>],
) -> Option<String> {
    let prefixo = format!("{rotulo}: ");
    // (mensagem, rótulos das vistas que a dizem), na ordem da primeira aparição.
    let mut grupos: Vec<(String, Vec<String>)> = Vec::new();
    let mut baloes: BTreeSet<Uuid> = BTreeSet::new();
    let mut tem_vista_de_corpo = false;
    for (c, fin) in cands.iter().zip(finais) {
        let Some(f) = fin else {
            continue;
        };
        let rotulo_da_vista = c
            .nome
            .strip_prefix(prefixo.as_str())
            .unwrap_or(&c.nome)
            .to_owned();
        for aviso in f
            .avisos
            .iter()
            .filter(|a| a.codigo != CodigoDeAviso::DadoADefinir)
        {
            match grupos.iter_mut().find(|(m, _)| *m == aviso.mensagem) {
                Some((_, rotulos)) => {
                    if !rotulos.contains(&rotulo_da_vista) {
                        rotulos.push(rotulo_da_vista.clone());
                    }
                }
                None => grupos.push((aviso.mensagem.clone(), vec![rotulo_da_vista.clone()])),
            }
        }
        if e_vista_de_corpo(c.conteudo) {
            tem_vista_de_corpo = true;
            baloes.extend(f.baloes.iter().copied());
        }
    }
    let mut partes: Vec<String> = grupos
        .iter()
        .map(|(mensagem, rotulos)| {
            format!(
                "{}: {}",
                lista_de_vistas(rotulos),
                sem_ponto_final(mensagem)
            )
        })
        .collect();
    if tem_vista_de_corpo && let Some(lista) = chapas_sem_balao(projeto, movel, &baloes) {
        partes.push(format!("sem balão em nenhuma vista: {lista}"));
    }
    if partes.is_empty() {
        None
    } else {
        Some(format!("{rotulo}: {}.", partes.join("; ")))
    }
}

/// As vistas de uma mensagem no aviso do móvel: até 6, por `juntar_e`; com mais, as 6 primeiras e "e mais N"
/// (D8, M7b: uma mensagem para dezenas de fichas não enche a linha).
fn lista_de_vistas(rotulos: &[String]) -> String {
    const MAX_VISTAS: usize = 6;
    if rotulos.len() <= MAX_VISTAS {
        return juntar_e(rotulos);
    }
    format!(
        "{} e mais {}",
        rotulos[..MAX_VISTAS].join(", "),
        rotulos.len() - MAX_VISTAS
    )
}

/// A mensagem sem o ponto final (um só), para juntar com "; " e fechar o aviso com um ponto só.
fn sem_ponto_final(mensagem: &str) -> &str {
    let limpa = mensagem.trim_end();
    limpa.strip_suffix('.').unwrap_or(limpa)
}

/// A primeira vista de escala automática com folha fixa que não cabe nessa folha na escala do piso da
/// faixa: é ela que limita a escala do móvel (o aviso de descida diz a folha dela). `None` se nenhuma.
fn vista_de_folha_fixa_que_limita(
    medidas: &mut Medidas<'_>,
    autos: &[usize],
    faixa: FaixaDeEscala,
    reserva: AlturaDoCarimbo,
) -> Option<(usize, FormatoDaPrancha)> {
    autos.iter().find_map(|&i| {
        let FolhaPedida::Fixa(folha_fixa) = medidas.cands[i].folha_cfg else {
            return None;
        };
        let caixa = medidas.caixa(i, faixa.piso)?;
        (!cabe_na_folha(caixa, faixa.piso, &folha_fixa, reserva)).then_some((i, folha_fixa))
    })
}

/// Os blocos de arranjo, na ordem: uma vista sozinha, ou o par interna e corte do trecho. O par só fica
/// junto se as duas vistas são da mesma folha, cabem e cabem numa prancha vazia dessa folha; senão
/// vira dois blocos.
fn blocos_do_movel(
    grupos: &[Grupo],
    finais: &[Option<Final>],
    reserva: AlturaDoCarimbo,
) -> Vec<Vec<usize>> {
    let mut blocos = Vec::new();
    for grupo in grupos {
        match *grupo {
            Grupo::Sozinha(i) => {
                if finais[i].is_some() {
                    blocos.push(vec![i]);
                }
            }
            Grupo::Par(a, b) => match (&finais[a], &finais[b]) {
                (Some(fa), Some(fb)) => {
                    let junto = fa.folha == fb.folha
                        && fa.cabe
                        && fb.cabe
                        && cabe_em_linhas(&fa.folha, reserva, &[fa.tamanho, fb.tamanho]);
                    if junto {
                        blocos.push(vec![a, b]);
                    } else {
                        blocos.push(vec![a]);
                        blocos.push(vec![b]);
                    }
                }
                (Some(_), None) => blocos.push(vec![a]),
                (None, Some(_)) => blocos.push(vec![b]),
                (None, None) => {}
            },
        }
    }
    blocos
}

/// O arranjo das vistas do móvel nas pranchas (seção 5, "Encher"): cada bloco entra na prancha aberta
/// se é da mesma folha e o conjunto ainda cabe em linha; senão abre prancha nova. Vista que não cabe
/// fica sozinha, e nada mais entra nessa prancha. Móvel novo sempre abre prancha (quem chama roda isto
/// por móvel).
fn pranchas_do_movel(
    finais: &[Option<Final>],
    blocos: Vec<Vec<usize>>,
    reserva: AlturaDoCarimbo,
) -> Vec<(Vec<usize>, FormatoDaPrancha)> {
    let mut pranchas: Vec<(Vec<usize>, FormatoDaPrancha)> = Vec::new();
    let mut aberta: Option<usize> = None;
    let fim = |i: usize| finais.get(i).and_then(Option::as_ref);
    for bloco in blocos {
        let Some(primeira) = bloco.first().and_then(|&i| fim(i)) else {
            continue;
        };
        let folha_b = primeira.folha;
        let so = bloco.iter().any(|&i| fim(i).is_some_and(|f| !f.cabe));
        if !so
            && let Some(k) = aberta
            && pranchas[k].1 == folha_b
        {
            let juntos: Vec<usize> = pranchas[k].0.iter().chain(bloco.iter()).copied().collect();
            let tamanhos: Vec<(f64, f64)> = juntos
                .iter()
                .filter_map(|&i| fim(i).map(|f| f.tamanho))
                .collect();
            if cabe_em_linhas(&folha_b, reserva, &tamanhos) {
                pranchas[k].0 = juntos;
                continue;
            }
        }
        pranchas.push((bloco, folha_b));
        aberta = if so { None } else { Some(pranchas.len() - 1) };
    }
    pranchas
}

// ---------------------------------------------------------------------------------------
// Carimbo e pendências
// ---------------------------------------------------------------------------------------

/// O carimbo de uma prancha do caderno dos móveis: a origem, os campos do caderno e o registro deles.
/// Sem a empresa, o padrão antigo de 52 mm (`AxiordosPadrao`); com ela, o bloco dela.
fn carimbo_do_caderno(campos: &BTreeMap<String, String>, modelo: &ModeloDoCarimbo) -> Carimbo {
    let mut c = Carimbo {
        modelo: modelo.clone(),
        ..Carimbo::default()
    };
    c.campos.insert(
        CAMPO_ORIGEM_CADERNO_MOVEIS.to_owned(),
        ETIQUETA_GERADO.to_owned(),
    );
    c.campos
        .extend(campos.iter().map(|(k, v)| (k.clone(), v.clone())));
    c.campos.insert(
        CAMPO_DO_CADERNO_MOVEIS.to_owned(),
        registro_dos_campos(campos),
    );
    c
}

/// O nome das pranchas em que o móvel aparece, separado por ", ", ou o índice se não tem prancha (`nome_do_indice`).
fn prancha_do_movel(
    pranchas_por_movel: &BTreeMap<Id<Movel>, Vec<String>>,
    movel: Id<Movel>,
    nome_do_indice: &str,
) -> String {
    match pranchas_por_movel.get(&movel) {
        Some(nomes) if !nomes.is_empty() => nomes.join(", "),
        _ => nome_do_indice.to_owned(),
    }
}

/// A pendência de vista que não cabe, no texto do D7 (com a escala fixa, diz a folha e a escala).
fn pendencia_de_nao_cabe(v: &VistaQueNaoCabe) -> Pendencia {
    let (motivo, descricao) = match (v.quadro, v.fixa, v.escala, v.folha_fixa) {
        (true, _, _, _) => (
            "o quadro não cabe na folha".to_owned(),
            format!(
                "O quadro \"{}\" não cabe na folha {}; escolha uma folha maior.",
                v.vista, v.folha
            ),
        ),
        // Prancha editada à mão: a vista de agora pode não ser a do plano, então o texto diz só a folha e a escala.
        (false, _, Some(den), _) if v.editada => (
            "a vista não cabe na folha com a escala de agora".to_owned(),
            format!(
                "A vista \"{}\" não cabe na folha {} a 1:{den}; aumente a folha ou mude a escala.",
                v.vista, v.folha
            ),
        ),
        (false, true, Some(den), _) => (
            "a vista não cabe na folha com a escala escolhida".to_owned(),
            format!(
                "A vista \"{}\" não cabe na folha {} a 1:{den} escolhida; aumente a folha ou mude a escala.",
                v.vista, v.folha
            ),
        ),
        (false, _, _, true) => (
            "a vista não cabe na folha fixa nem na menor escala".to_owned(),
            format!(
                "A vista \"{}\" não cabe na folha {} escolhida nem na menor escala; aumente a folha.",
                v.vista, v.folha
            ),
        ),
        _ => (
            "a vista não cabe na maior folha nem na menor escala".to_owned(),
            format!(
                "A vista \"{}\" não cabe na maior folha nem na menor escala: a prancha sairia cortada.",
                v.vista
            ),
        ),
    };
    Pendencia {
        tipo: TipoDePendencia::VistaNaoCabe,
        objeto: v.movel.map(IdQualquer::de),
        campo: "escala".to_owned(),
        descricao,
        motivo,
        prancha: v.prancha.clone(),
    }
}

/// Uma janela de vista de móvel numa prancha do caderno: onde está, o que mostra e a caixa dela no modelo.
struct JanelaDeVista {
    prancha: Id<Prancha>,
    nome_da_prancha: String,
    vista: String,
    movel: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
    den: u32,
    janela: [f64; 4],
}

/// A janela de uma vista (mm do modelo): o centro da vista, e a largura e a altura do papel na escala `den`.
fn janela_no_modelo(j: &Janela, den: u32) -> [f64; 4] {
    let d = f64::from(den);
    let (w, h) = (j.largura * d / 2.0, j.altura * d / 2.0);
    [
        j.centro_vista.x - w,
        j.centro_vista.y - h,
        j.centro_vista.x + w,
        j.centro_vista.y + h,
    ]
}

/// Se a caixa do desenho (mm do modelo) passa da janela, com a tolerância de 0,05 mm de papel na escala `den`.
fn caixa_passa_da_janela(caixa: [f64; 4], janela: [f64; 4], den: u32) -> bool {
    let tol = TOLERANCIA_DA_JANELA_MM * f64::from(den);
    caixa[0] < janela[0] - tol
        || caixa[1] < janela[1] - tol
        || caixa[2] > janela[2] + tol
        || caixa[3] > janela[3] + tol
}

/// As pendências do caderno dos móveis, para os móveis dados, na ordem deles: ambiente sem código (uma
/// por ambiente), móvel sem número, peças sem número (com a contagem), ferragem com dado A DEFINIR (com a
/// contagem), móvel sem peça, e vista que não cabe. `pranchas_por_movel` diz em que pranchas cada móvel
/// aparece (sem entrada = o índice); `nao_cabem` são as vistas que não cabem, com o móvel dela.
pub fn pendencias_dos_moveis(
    projeto: &Projeto,
    moveis: &[Id<Movel>],
    pranchas_por_movel: &BTreeMap<Id<Movel>, Vec<String>>,
    nao_cabem: &[VistaQueNaoCabe],
    nome_do_indice: &str,
) -> Vec<Pendencia> {
    // Peças por móvel (total e sem número) e ferragens com item A DEFINIR: um mapa, numa passada só.
    let mut pecas: BTreeMap<Id<Movel>, (usize, usize)> = BTreeMap::new();
    for (_, c) in projeto.vista().chapas().iter() {
        let contagem = pecas.entry(c.movel).or_default();
        contagem.0 += 1;
        if c.numero == 0 {
            contagem.1 += 1;
        }
    }
    let mut ferragens_a_definir: BTreeMap<Id<Movel>, usize> = BTreeMap::new();
    for (_, f) in projeto.vista().ferragens().iter() {
        if projeto.itens_ferragem().obter(f.item).is_none() {
            *ferragens_a_definir.entry(f.movel).or_default() += 1;
        }
    }

    let mut lista = Vec::new();
    let mut ambientes_vistos: BTreeSet<Id<Ambiente>> = BTreeSet::new();
    let campo_vazio =
        |objeto: IdQualquer, campo: &str, motivo: &str, prancha: &str, descricao: String| {
            Pendencia {
                tipo: TipoDePendencia::CampoVazio,
                objeto: Some(objeto),
                campo: campo.to_owned(),
                descricao,
                motivo: motivo.to_owned(),
                prancha: prancha.to_owned(),
            }
        };
    for movel in moveis {
        let Some(m) = projeto.moveis().obter(*movel) else {
            continue;
        };
        let prancha = prancha_do_movel(pranchas_por_movel, *movel, nome_do_indice);
        let ambiente = projeto.ambientes().obter(m.ambiente);
        if let Some(a) = ambiente
            && a.codigo == 0
            && ambientes_vistos.insert(m.ambiente)
        {
            lista.push(campo_vazio(
                IdQualquer::de(m.ambiente),
                "codigo",
                MOTIVO_QUADRO,
                &prancha,
                format!(
                    "O ambiente «{}» não tem código: os números dos móveis dele saem como A DEFINIR.",
                    a.nome
                ),
            ));
        }
        if m.numero == 0 {
            lista.push(campo_vazio(
                IdQualquer::de(*movel),
                "numero",
                MOTIVO_QUADRO,
                &prancha,
                format!("O móvel «{}» não tem número: sai como A DEFINIR.", m.nome),
            ));
        }
        let (total, sem_numero) = pecas.get(movel).copied().unwrap_or((0, 0));
        if sem_numero > 0 {
            lista.push(campo_vazio(
                IdQualquer::de(*movel),
                "numero das peças",
                MOTIVO_QUADRO,
                &prancha,
                format!(
                    "{sem_numero} peça(s) do móvel «{}» sem número: saem como A DEFINIR.",
                    m.nome
                ),
            ));
        }
        let a_definir = ferragens_a_definir.get(movel).copied().unwrap_or(0);
        if a_definir > 0 {
            lista.push(campo_vazio(
                IdQualquer::de(*movel),
                "ferragem",
                MOTIVO_QUADRO,
                &prancha,
                format!(
                    "{a_definir} ferragem(ns) do móvel «{}» com dado A DEFINIR.",
                    m.nome
                ),
            ));
        }
        if total == 0 {
            lista.push(campo_vazio(
                IdQualquer::de(*movel),
                "peças",
                "móvel sem chapa: não tem vista nem quadro",
                &prancha,
                format!("O móvel «{}» não tem peças: não sai no caderno.", m.nome),
            ));
        }
        for v in nao_cabem.iter().filter(|v| v.movel == Some(*movel)) {
            lista.push(pendencia_de_nao_cabe(v));
        }
    }
    for v in nao_cabem.iter().filter(|v| v.movel.is_none()) {
        lista.push(pendencia_de_nao_cabe(v));
    }
    lista
}

/// Como está a vista do móvel numa prancha editada, com o conteúdo e a escala de agora (T6 do D7). `Vazia`: a vista
/// não se desenha (a pendência é "ficou vazia", nunca "não cabe"). `NaoCabe`: o desenho passa da folha. `Cabe` senão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SituacaoDaVista {
    Cabe,
    NaoCabe,
    Vazia,
}

fn situacao_agora(
    projeto: &Projeto,
    id_pr: Id<Prancha>,
    prancha: &Prancha,
    movel: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
    den: u32,
) -> SituacaoDaVista {
    let vista = desenhar(projeto, movel, conteudo, den);
    let Some(caixa) = caixa_da_janela(&vista.documento, conteudo, den) else {
        return SituacaoDaVista::Vazia;
    };
    let reserva = AlturaDoCarimbo::da_prancha(projeto, id_pr, prancha);
    if cabe_na_folha(caixa, den, &prancha.formato, reserva) {
        SituacaoDaVista::Cabe
    } else {
        SituacaoDaVista::NaoCabe
    }
}

/// As pendências do caderno dos móveis no projeto (o que trava o PDF final). Os móveis conferidos são os das
/// vistas das pranchas do caderno e os do registro (`MOVEIS_DO_CADERNO`) que ainda existem, com peças ou não.
/// O registro de um móvel está em todas as pranchas dele, editadas ou não. Móvel "mudou" (uma pendência por móvel) se
/// alguma prancha NÃO editada dele tem digital diferente da de agora, ou se nenhum registro é igual a ela (M5b,
/// correções 3, item 1). Senão, está em dia: a prancha editada que ficou para trás mede a janela das vistas dele, só
/// acusa a vista que não cabe mais ou que ficou vazia, e confere se o caderno mostra todas as vistas do tipo dela
/// (página do quadro, trecho). Móvel do registro que não existe mais é "apagado" (ver as regras no corpo). O "não
/// cabe" gravado é refeito, com a vista de agora, numa prancha editada.
pub(super) fn pendencias_do_caderno_dos_moveis(projeto: &Projeto) -> Vec<Pendencia> {
    pendencias_e_indice_velho(projeto).0
}

/// O índice dos móveis está velho: o que o caderno dos móveis (a janela e a conferência do registro) manda gerar
/// de novo. Não olha as pendências da folha editada à mão que cita móvel apagado: só o móvel que mudou e o
/// que apagado numa folha não editada (ver `pendencias_e_indice_velho`).
pub(super) fn indice_dos_moveis_velho(projeto: &Projeto) -> bool {
    pendencias_e_indice_velho(projeto).1
}

/// As pendências do caderno dos móveis, e se o índice está velho (`mudou` ou `gerar_de_novo` não vazios).
fn pendencias_e_indice_velho(projeto: &Projeto) -> (Vec<Pendencia>, bool) {
    let vista = projeto.vista();
    let editadas = super::nucleo::editadas_do_caderno(vista, TipoDeCaderno::Marcenaria);
    // O desenho de cada prancha num mapa, numa passada (o `desenho_da_prancha` varre todos os desenhos).
    let desenho_da_prancha_de = desenhos_por_prancha(vista);
    let mut editadas_no_caderno: BTreeSet<Id<Prancha>> = BTreeSet::new();
    let mut pranchas_por_movel: BTreeMap<Id<Movel>, Vec<String>> = BTreeMap::new();
    let mut nao_cabem: Vec<VistaQueNaoCabe> = Vec::new();
    let mut moveis: BTreeSet<Id<Movel>> = BTreeSet::new();
    // O nome que a pendência cita para o móvel sem prancha: a primeira prancha de índice não editada (sem vista).
    let mut indice_que_se_cita: Option<String> = None;
    let mut janelas: Vec<JanelaDeVista> = Vec::new();
    // O registro de cada prancha do caderno: (prancha, móvel, digital gravada).
    let mut registro: Vec<(Id<Prancha>, Id<Movel>, String)> = Vec::new();

    for (id_pr, prancha) in vista.pranchas_em_ordem() {
        if caderno_da_prancha(&prancha.carimbo) != Some(TipoDeCaderno::Marcenaria) {
            continue;
        }
        let editada = editadas.contains(&id_pr)
            || prancha
                .carimbo
                .campos
                .get(CAMPO_ORIGEM_CADERNO_MOVEIS)
                .map(String::as_str)
                == Some(super::ETIQUETA_EDITADO);
        if editada {
            editadas_no_caderno.insert(id_pr);
        }
        // Vistas de marcenaria desta prancha: (nome, móvel, conteúdo, escala).
        let mut vistas: Vec<(String, Id<Movel>, ConteudoDaMarcenaria, u32)> = Vec::new();
        if let Some(desenho) = desenho_da_prancha_de.get(&id_pr) {
            for f in &desenho.documento.folhas {
                for e in &f.entidades {
                    let Forma2D::Janela(j) = &e.forma else {
                        continue;
                    };
                    let Some(def) = j.vista.and_then(|v| projeto.obter(v)) else {
                        continue;
                    };
                    if let TipoDaVista::DetalheDeMarcenaria { movel, conteudo } = def.tipo {
                        let den = def.escala.denominador();
                        vistas.push((def.nome.clone(), movel, conteudo, den));
                        janelas.push(JanelaDeVista {
                            prancha: id_pr,
                            nome_da_prancha: prancha.nome.clone(),
                            vista: def.nome.clone(),
                            movel,
                            conteudo,
                            den,
                            janela: janela_no_modelo(j, den),
                        });
                    }
                }
            }
        }
        if vistas.is_empty() && !editada && indice_que_se_cita.is_none() {
            indice_que_se_cita = Some(prancha.nome.clone());
        }
        for (_, movel, _, _) in &vistas {
            moveis.insert(*movel);
            let nomes = pranchas_por_movel.entry(*movel).or_default();
            if !nomes.contains(&prancha.nome) {
                nomes.push(prancha.nome.clone());
            }
        }
        let campo_nao_cabe = TipoDeCaderno::Marcenaria.campo_nao_cabe();
        if let Some(nome_da_vista) = prancha.carimbo.campos.get(campo_nao_cabe) {
            let fixa = prancha
                .carimbo
                .campos
                .contains_key(TipoDeCaderno::Marcenaria.campo_nao_cabe_fixa());
            let folha_fixa = prancha
                .carimbo
                .campos
                .contains_key(CAMPO_NAO_CABE_FOLHA_FIXA_MOVEIS);
            if editada {
                // Editada (M5b, correções 4, item 1): acusa cada vista da prancha que não cabe de agora, com o nome de
                // agora (o gravado pode ter mudado, e a vista pode nem ter o mesmo nome). Vista vazia sai como "ficou
                // vazia" (na janela), e janela apagada não pendura nada (M5b, correções 3, item 5).
                for (nome, movel, conteudo, den) in &vistas {
                    if situacao_agora(projeto, id_pr, prancha, *movel, *conteudo, *den)
                        != SituacaoDaVista::NaoCabe
                        || nao_cabem
                            .iter()
                            .any(|v| v.prancha == prancha.nome && v.vista == *nome)
                    {
                        continue;
                    }
                    nao_cabem.push(VistaQueNaoCabe {
                        movel: Some(*movel),
                        prancha: prancha.nome.clone(),
                        vista: nome.clone(),
                        fixa,
                        quadro: conteudo.e_quadro(),
                        folha_fixa,
                        editada,
                        folha: prancha.formato.rotulo(),
                        escala: Some(*den),
                    });
                }
            } else {
                let achada = vistas.iter().find(|(nome, ..)| nome == nome_da_vista);
                nao_cabem.push(VistaQueNaoCabe {
                    movel: achada.map(|(_, m, _, _)| *m),
                    prancha: prancha.nome.clone(),
                    vista: nome_da_vista.clone(),
                    fixa,
                    quadro: achada.is_some_and(|(_, _, conteudo, _)| conteudo.e_quadro()),
                    folha_fixa,
                    editada,
                    folha: prancha.formato.rotulo(),
                    escala: achada.map(|(_, _, _, d)| *d),
                });
            }
        }
        // Todas as chaves do registro da prancha (`MOVEIS_DO_CADERNO`, `MOVEIS_DO_CADERNO_2`...).
        for (chave, texto) in &prancha.carimbo.campos {
            if !super::nucleo::e_chave_do_registro_dos_moveis(chave) {
                continue;
            }
            for pedaco in texto.split(',') {
                let Some((uuid, digital)) = pedaco.trim().split_once(':') else {
                    continue;
                };
                let Ok(uuid) = Uuid::parse_str(uuid) else {
                    continue;
                };
                let id = Id::<Movel>::de_uuid(uuid);
                moveis.insert(id);
                registro.push((id_pr, id, digital.to_owned()));
            }
        }
    }
    let ha_indice_novo = indice_que_se_cita.is_some();
    let nome_do_indice = indice_que_se_cita.unwrap_or_else(|| NOME_DO_INDICE.to_owned());

    // A digital de agora de cada móvel do registro que ainda existe, numa passada só.
    let existentes: Vec<Id<Movel>> = moveis
        .iter()
        .copied()
        .filter(|m| vista.moveis().obter(*m).is_some())
        .collect();
    let agora = digitais_dos_moveis(projeto, &existentes);
    // O registro de cada móvel, na ordem das pranchas: (prancha, digital gravada).
    let mut por_movel: BTreeMap<Id<Movel>, Vec<(Id<Prancha>, String)>> = BTreeMap::new();
    for (id_pr, movel, gravada) in &registro {
        por_movel
            .entry(*movel)
            .or_default()
            .push((*id_pr, gravada.clone()));
    }
    let rotulos = rotulos_de_todos(projeto);
    // "Mudou": alguma prancha NÃO editada do móvel tem digital diferente da de agora, ou nenhum registro dele é igual
    // a ela (M5b, correções 3, item 1). Senão, o móvel está em dia, e a prancha editada que ficou para trás confere
    // as janelas e as vistas dele (abaixo).
    let mut mudou: BTreeSet<Id<Movel>> = BTreeSet::new();
    let mut em_dia_na_editada: BTreeSet<(Id<Prancha>, Id<Movel>)> = BTreeSet::new();
    // Móvel apagado (sem digital de agora): uma pendência se alguma prancha não editada o registra; por prancha
    // editada, se ela tem a janela dele; e, se ela é só índice (sem janela de móvel nenhum), "gere de novo" quando
    // não há índice novo não editado. Editada com outras janelas e sem a dele: nada.
    let mut apagado_em_nao_editada: Vec<Id<Prancha>> = Vec::new();
    let mut apagado_em_editada: Vec<Id<Prancha>> = Vec::new();
    let mut apagado_no_indice_editado: Vec<Id<Prancha>> = Vec::new();
    for (movel, entradas) in &por_movel {
        match agora.get(movel) {
            None => {
                for (id_pr, _) in entradas {
                    let lista = if !editadas_no_caderno.contains(id_pr) {
                        &mut apagado_em_nao_editada
                    } else if janelas
                        .iter()
                        .any(|j| j.prancha == *id_pr && j.movel == *movel)
                    {
                        &mut apagado_em_editada
                    } else if !janelas.iter().any(|j| j.prancha == *id_pr) {
                        &mut apagado_no_indice_editado
                    } else {
                        continue;
                    };
                    if !lista.contains(id_pr) {
                        lista.push(*id_pr);
                    }
                }
            }
            Some(atual) => {
                let alguma_igual = entradas.iter().any(|(_, gravada)| gravada == atual);
                let nao_editada_difere = entradas.iter().any(|(id_pr, gravada)| {
                    !editadas_no_caderno.contains(id_pr) && gravada != atual
                });
                if !alguma_igual || nao_editada_difere {
                    mudou.insert(*movel);
                } else {
                    for (id_pr, gravada) in entradas {
                        if editadas_no_caderno.contains(id_pr) && gravada != atual {
                            em_dia_na_editada.insert((*id_pr, *movel));
                        }
                    }
                }
            }
        }
    }

    // Janela de móvel que já não existe, numa prancha editada, pende mesmo que o registro dela não o leve (M5b,
    // correções 5a, item 3): uma pendência por prancha.
    for j in &janelas {
        if editadas_no_caderno.contains(&j.prancha)
            && vista.moveis().obter(j.movel).is_none()
            && !apagado_em_editada.contains(&j.prancha)
        {
            apagado_em_editada.push(j.prancha);
        }
    }

    // M5b, correções 4, item 5, e correções 5a (D1, D3): a prancha de móvel que não foi editada e leva outro rótulo que o
    // de agora (o do dono dela) põe o móvel em "mudou". As editadas são conferidas adiante.
    let todas = rotulos_das_pranchas(vista, &desenho_da_prancha_de, &editadas_no_caderno);
    let mapa = mapa_do_caderno(&todas);
    for r in todas.iter().filter(|r| !r.editada) {
        let Some(dono) = r.dono else {
            continue;
        };
        let Some(rotulo_agora) = rotulos.get(&dono) else {
            continue;
        };
        if r.gravados
            .iter()
            .any(|(m, g)| *m == dono && g != rotulo_agora)
        {
            mudou.insert(dono);
        }
    }

    let ordem: Vec<Id<Movel>> = ordem_dos_moveis(projeto, &SelecaoDeMoveis::Todos)
        .into_iter()
        .filter(|m| moveis.contains(m))
        .collect();
    let mut lista = pendencias_dos_moveis(
        projeto,
        &ordem,
        &pranchas_por_movel,
        &nao_cabem,
        &nome_do_indice,
    );

    // Numa prancha editada em que o móvel está em dia, mede-se a janela de cada vista dele.
    for j in &janelas {
        if !em_dia_na_editada.contains(&(j.prancha, j.movel)) {
            continue;
        }
        let ja_esta = nao_cabem
            .iter()
            .any(|v| v.prancha == j.nome_da_prancha && v.vista == j.vista);
        if ja_esta {
            continue;
        }
        let desenho = desenhar(projeto, j.movel, j.conteudo, j.den);
        let Some(caixa) = caixa_desenhada(&desenho.documento) else {
            lista.push(Pendencia {
                tipo: TipoDePendencia::VistaNaoCabe,
                objeto: Some(IdQualquer::de(j.movel)),
                campo: "escala".to_owned(),
                descricao: format!(
                    "A vista \"{}\" da prancha \"{}\", editada à mão, ficou vazia: apague a janela dela ou a prancha.",
                    j.vista, j.nome_da_prancha
                ),
                motivo: "a vista ficou vazia na prancha editada".to_owned(),
                prancha: j.nome_da_prancha.clone(),
            });
            continue;
        };
        let medida = medida_na_janela(caixa, j.conteudo, j.den);
        if caixa_passa_da_janela(medida, j.janela, j.den) {
            lista.push(Pendencia {
                tipo: TipoDePendencia::VistaNaoCabe,
                objeto: Some(IdQualquer::de(j.movel)),
                campo: "escala".to_owned(),
                descricao: format!(
                    "A vista \"{}\" não cabe mais na janela da prancha \"{}\", editada à mão: aumente a janela ou apague a prancha e gere o caderno de novo.",
                    j.vista, j.nome_da_prancha
                ),
                motivo: "a vista não cabe mais na janela da prancha editada".to_owned(),
                prancha: j.nome_da_prancha.clone(),
            });
        }
    }

    // Falta página: a prancha editada de um móvel em dia mostra um tipo de vista (interna, corte, quadro de peças
    // ou de ferragens). Cada vista desse tipo que o móvel tem hoje (cada trecho, cada página do quadro) tem de estar
    // numa janela do caderno, de qualquer prancha. A que falta vira pendência, uma por vista (M5b, correções 3, item 2).
    // Com a ficha ligada (D8, M7b): peça nova com furação aparece como faltando numa prancha editada que mostra fichas.
    let padrao = OpcoesDoCadernoDosMoveis {
        incluir_ficha_de_peca: true,
        ..OpcoesDoCadernoDosMoveis::default()
    };
    let mut faltam: Vec<(Id<Movel>, String, String)> = Vec::new();
    for (id_editada, movel) in &em_dia_na_editada {
        let rotulo = rotulos.get(movel).cloned().unwrap_or_default();
        let tipos: Vec<_> = janelas
            .iter()
            .filter(|j| j.prancha == *id_editada && j.movel == *movel)
            .map(|j| std::mem::discriminant(&j.conteudo))
            .collect();
        if tipos.is_empty() {
            continue;
        }
        // A escala da conta é a de uma janela qualquer do móvel nessa prancha (M5b, correções 4, item 2).
        let den_da_editada = janelas
            .iter()
            .find(|j| j.prancha == *id_editada && j.movel == *movel)
            .map(|j| j.den);
        let (cands, _) = candidatas_do_movel(projeto, *movel, &rotulo, &padrao);
        for c in cands {
            if c.conteudo == ConteudoDaMarcenaria::Externa
                || !tipos.contains(&std::mem::discriminant(&c.conteudo))
                || janelas
                    .iter()
                    .any(|j| j.movel == *movel && j.conteudo == c.conteudo)
            {
                continue;
            }
            let Some(den) = den_da_editada else {
                continue;
            };
            // Vista que não desenha nada (sem peças no trecho, por exemplo) não falta: não há o que mostrar.
            if caixa_desenhada(&desenhar(projeto, *movel, c.conteudo, den).documento).is_none() {
                continue;
            }
            let vista = c
                .nome
                .strip_prefix(&format!("{rotulo}: "))
                .unwrap_or(&c.nome)
                .to_owned();
            if !faltam.iter().any(|(m, v, _)| m == movel && *v == vista) {
                faltam.push((*movel, vista, rotulo.clone()));
            }
        }
    }
    for (movel, vista, rotulo) in faltam {
        lista.push(Pendencia {
            tipo: TipoDePendencia::MovelMudou,
            objeto: Some(IdQualquer::de(movel)),
            campo: "caderno".to_owned(),
            descricao: format!(
                "O caderno não mostra {vista} do móvel {rotulo}; gere o caderno de novo com esse tipo de vista ligado."
            ),
            motivo: "falta uma vista do móvel no caderno".to_owned(),
            prancha: prancha_do_movel(&pranchas_por_movel, movel, &nome_do_indice),
        });
    }

    for movel in &mudou {
        let rotulo = rotulos
            .get(movel)
            .cloned()
            .or_else(|| projeto.moveis().obter(*movel).map(|m| m.nome.clone()))
            .unwrap_or_default();
        // Sem peças, o móvel só aparece no índice: ele tem de estar ligado para o registro dele voltar.
        let indice = if projeto.chapas_do_movel(*movel).next().is_none() {
            " e o índice ligado"
        } else {
            ""
        };
        lista.push(Pendencia {
            tipo: TipoDePendencia::MovelMudou,
            objeto: Some(IdQualquer::de(*movel)),
            campo: "caderno".to_owned(),
            descricao: format!(
                "O móvel {rotulo} mudou depois de gerar o caderno dos móveis; gere o caderno de novo com ele marcado{indice}."
            ),
            motivo: "o móvel mudou depois de gerar o caderno".to_owned(),
            prancha: prancha_do_movel(&pranchas_por_movel, *movel, &nome_do_indice),
        });
    }

    // Editada (M5b, correções 4, item 5; correções 5a, item 2): cita um nome velho de móvel que existe, no nome da
    // prancha (se ela é do móvel) ou no nome das janelas dele. Móvel que já está em "mudou" não sai aqui.
    for r in todas.iter().filter(|r| r.editada) {
        for movel in moveis_do_rotulo(r, &rotulos) {
            if mudou.contains(&movel) {
                continue;
            }
            let Some(agora_do_movel) = rotulos.get(&movel) else {
                continue;
            };
            let velhos = velhos_do_movel(&mapa, r, movel, agora_do_movel);
            let mut nomes: Vec<String> = Vec::new();
            if r.dono == Some(movel) {
                nomes.push(r.nome.clone());
            }
            nomes.extend(
                r.vistas
                    .iter()
                    .filter(|(_, _, m)| *m == movel)
                    .map(|(_, nome, _)| nome.clone()),
            );
            if let Some(velho) = velhos
                .iter()
                .find(|v| nomes.iter().any(|n| cita(n, v, agora_do_movel)))
            {
                lista.push(Pendencia {
                    tipo: TipoDePendencia::MovelMudou,
                    objeto: Some(IdQualquer::de(movel)),
                    campo: "caderno".to_owned(),
                    descricao: format!(
                        "A prancha \"{}\", editada à mão, cita o nome antigo do móvel ({velho}; hoje é {agora_do_movel}): gere o caderno de novo; se continuar, corrija o nome da prancha ou o título da vista.",
                        r.nome
                    ),
                    motivo: "a prancha editada cita o nome antigo do móvel".to_owned(),
                    prancha: r.nome.clone(),
                });
            }
        }
    }

    // "Gere de novo", uma só: uma prancha não editada cita o móvel apagado, ou uma editada que é só índice cita, e
    // não há índice novo não editado para o substituir.
    let mut gerar_de_novo: Vec<Id<Prancha>> = apagado_em_nao_editada.clone();
    if !ha_indice_novo {
        for id in &apagado_no_indice_editado {
            if !gerar_de_novo.contains(id) {
                gerar_de_novo.push(*id);
            }
        }
    }
    if !gerar_de_novo.is_empty() {
        let mut nomes: Vec<String> = Vec::new();
        for id in &gerar_de_novo {
            if let Some(nome) = projeto.obter(*id).map(|p| p.nome.clone())
                && !nomes.contains(&nome)
            {
                nomes.push(nome);
            }
        }
        // Os textos dizem o que fazer (M5b, correções 4, item 3): com pranchas não editadas citando o móvel, gerar de
        // novo resolve; só com a prancha editada (índice), é preciso o índice ligado ou apagar a prancha.
        let citadas = nomes
            .iter()
            .map(|n| format!("\"{n}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let quais = if nomes.len() > 1 {
            format!("as pranchas {citadas}")
        } else {
            format!("a prancha {citadas}")
        };
        let descricao = if apagado_em_nao_editada.is_empty() {
            format!(
                "Um móvel do caderno foi apagado; gere o caderno dos móveis de novo com o índice ligado, ou apague {quais}."
            )
        } else {
            format!(
                "Um móvel do caderno foi apagado; gere o caderno dos móveis de novo ou apague {quais}."
            )
        };
        lista.push(Pendencia {
            tipo: TipoDePendencia::MovelMudou,
            objeto: None,
            campo: "caderno".to_owned(),
            descricao,
            motivo: "o móvel foi apagado depois de gerar o caderno".to_owned(),
            prancha: nomes.join(", "),
        });
    }
    for id in &apagado_em_editada {
        let Some(prancha) = projeto.obter(*id) else {
            continue;
        };
        let nome = prancha.nome.clone();
        // Com o dono ainda existente, a prancha fica e o que sai é a janela do móvel apagado (M5b, correções 6, item 4).
        let descricao = if dono_da_prancha(vista, prancha).is_some() {
            format!(
                "A prancha \"{nome}\", editada à mão, mostra um móvel que foi apagado: apague a janela dele."
            )
        } else {
            format!(
                "A prancha \"{nome}\", editada à mão, cita um móvel que foi apagado: apague a prancha."
            )
        };
        lista.push(Pendencia {
            tipo: TipoDePendencia::MovelMudou,
            objeto: None,
            campo: "caderno".to_owned(),
            descricao,
            motivo: "o móvel foi apagado depois de gerar o caderno".to_owned(),
            prancha: nome,
        });
    }
    let velho = !mudou.is_empty() || !gerar_de_novo.is_empty();
    (lista, velho)
}

// ---------------------------------------------------------------------------------------
// Rótulo da prancha editada (M5b, correções 4, item 5; correções 5a, itens 1 a 4)
// ---------------------------------------------------------------------------------------

/// O número de um rótulo: o começo até o primeiro espaço ("A-01"). "A DEFINIR" não tem número (M5b, correções 5b, item 1).
fn numero_do_rotulo(rotulo: &str) -> Option<&str> {
    if rotulo.starts_with("A DEFINIR") {
        return None;
    }
    rotulo.split(' ').next().filter(|n| !n.is_empty())
}

/// Se `palavra` aparece em `texto` como palavra inteira: antes dela não há letra nem dígito; depois, não há dígito.
fn palavra_inteira_em(texto: &str, palavra: &str) -> bool {
    texto.match_indices(palavra).any(|(i, _)| {
        let antes_ok = texto[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let depois_ok = texto[i + palavra.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_digit());
        antes_ok && depois_ok
    })
}

/// Se `texto` cita `velho`, sem contar `novo` (que pode conter `velho`, como "A-01 Armário alto" contém "A-01 Armário"):
/// tira as ocorrências de `novo` primeiro. Com `velho` vazio, não cita. Cita também o NÚMERO velho, como palavra inteira,
/// quando o número mudou (M5b, correções 5b, item 1): "A-01: vista frontal" cita "A-01 Armário" se o móvel virou A-05.
fn cita(texto: &str, velho: &str, novo: &str) -> bool {
    if velho.is_empty() {
        return false;
    }
    let sem_novo = if novo.is_empty() {
        texto.to_owned()
    } else {
        texto.replace(novo, " ")
    };
    if sem_novo.contains(velho) {
        return true;
    }
    match numero_do_rotulo(velho) {
        Some(numero) if numero_do_rotulo(novo) != Some(numero) => {
            palavra_inteira_em(&sem_novo, numero)
        }
        _ => false,
    }
}

/// O nome trocado cabe no teto de nome do modelo (`modelo::MAX_CARACTERES_DO_NOME`, 200 caracteres). Se não cabe, a
/// troca não acontece e a pendência avisa (M5b, correções 5b, item 2).
fn cabe_no_nome(nome: &str) -> bool {
    nome.chars().count() <= modelo::MAX_CARACTERES_DO_NOME
}

/// O nome de prancha com o rótulo trocado: `velho` igual ao nome, ou seguido de " (" (a folha 2 e as seguintes). Se o
/// nome já tem o rótulo novo, não troca de novo: senão o sufixo cresce a cada geração (M5b, correções 6, item 1).
fn nome_de_prancha_com_rotulo_novo(nome: &str, velho: &str, novo: &str) -> Option<String> {
    let ja_tem_o_novo = nome
        .strip_prefix(novo)
        .is_some_and(|r| r.is_empty() || r.starts_with(" ("));
    if ja_tem_o_novo {
        return None;
    }
    let resto = nome.strip_prefix(velho)?;
    (resto.is_empty() || resto.starts_with(" (")).then(|| format!("{novo}{resto}"))
}

/// O nome de vista com o rótulo trocado: `velho` seguido de ": " (o título da vista de um móvel). Se o nome já começa com
/// o rótulo novo e ": ", não troca de novo (M5b, correções 6, item 1).
fn vista_com_rotulo_novo(nome: &str, velho: &str, novo: &str) -> Option<String> {
    if nome.strip_prefix(novo).is_some_and(|r| r.starts_with(": ")) {
        return None;
    }
    let resto = nome.strip_prefix(velho)?;
    resto.starts_with(": ").then(|| format!("{novo}{resto}"))
}

/// Os pares `uuid=rótulo` de um campo do carimbo, uma linha por móvel (M5b, correções 5a, item 2). A separação é no
/// PRIMEIRO `=`, porque o rótulo pode ter `=`; linha que não se entende (sem `=`, uuid inválido, rótulo vazio) sai.
fn linhas_de_rotulos(texto: Option<&String>) -> Vec<(Id<Movel>, String)> {
    texto
        .into_iter()
        .flat_map(|t| t.lines())
        .filter_map(|linha| {
            let (uuid, rotulo) = linha.split_once('=')?;
            let uuid = Uuid::parse_str(uuid.trim()).ok()?;
            (!rotulo.is_empty()).then(|| (Id::<Movel>::de_uuid(uuid), rotulo.to_owned()))
        })
        .collect()
}

/// O texto de um campo de pares `uuid=rótulo`, uma linha por móvel, na ordem dada, até a última linha inteira que cabe no
/// teto do campo (`modelo::MAX_CARACTERES_DO_CAMPO`). O dono vem primeiro e é o último a sair (M5b, correções 6, item 2).
fn texto_de_rotulos(linhas: &[(Id<Movel>, String)]) -> String {
    let mut texto = String::new();
    for (m, rotulo) in linhas {
        let linha = format!("{m}={rotulo}");
        let separador = usize::from(!texto.is_empty());
        if texto.chars().count() + separador + linha.chars().count()
            > modelo::MAX_CARACTERES_DO_CAMPO
        {
            break;
        }
        if separador == 1 {
            texto.push('\n');
        }
        texto.push_str(&linha);
    }
    texto
}

/// O dono da prancha de móvel: o PRIMEIRO móvel do registro (`MOVEIS_DO_CADERNO`), se ele ainda existe (M5b, correções
/// 5a, item 1). Sem dono, a prancha não retitula nem pende rótulo.
fn dono_da_prancha(projeto: VistaProjeto<'_>, prancha: &Prancha) -> Option<Id<Movel>> {
    let primeiro = prancha
        .carimbo
        .campos
        .get(CAMPO_MOVEIS_DO_CADERNO)?
        .split(',')
        .next()?;
    let (uuid, _) = primeiro.trim().split_once(':')?;
    let id = Id::<Movel>::de_uuid(Uuid::parse_str(uuid).ok()?);
    projeto.moveis().obter(id).is_some().then_some(id)
}

/// O desenho de cada prancha num mapa, numa passada (M5b, correções 5a, item 4): o primeiro desenho de cada uma, como o
/// `desenho_da_prancha` acharia. Quem chama já o monta e o passa adiante.
fn desenhos_por_prancha(vista: VistaProjeto<'_>) -> BTreeMap<Id<Prancha>, &Desenho2D> {
    let mut mapa = BTreeMap::new();
    for (_, d) in vista.desenhos().iter() {
        if let DonoDesenho::Prancha { prancha } = d.dono {
            mapa.entry(prancha).or_insert(d);
        }
    }
    mapa
}

/// As janelas de marcenaria que a prancha mostra, na ordem: `(vista, nome, móvel)`, sem repetir a vista.
fn vistas_de_marcenaria(
    projeto: VistaProjeto<'_>,
    desenho: Option<&Desenho2D>,
) -> Vec<(Id<DefinicaoDeVista>, String, Id<Movel>)> {
    let mut vistas = Vec::new();
    let Some(desenho) = desenho else {
        return vistas;
    };
    for f in &desenho.documento.folhas {
        for e in &f.entidades {
            let Forma2D::Janela(j) = &e.forma else {
                continue;
            };
            let Some(id_v) = j.vista else {
                continue;
            };
            let Some(def) = projeto.obter(id_v) else {
                continue;
            };
            if let TipoDaVista::DetalheDeMarcenaria { movel, .. } = def.tipo
                && !vistas.iter().any(|(v, _, _)| *v == id_v)
            {
                vistas.push((id_v, def.nome.clone(), movel));
            }
        }
    }
    vistas
}

/// Uma prancha de móvel do caderno com `ROTULO_DO_MOVEL` (M5b, correções 5a): o que a troca de rótulo e a conferência
/// leem.
struct RotuloDaPrancha {
    id: Id<Prancha>,
    nome: String,
    editada: bool,
    /// O dono (o primeiro do registro), se ainda existe.
    dono: Option<Id<Movel>>,
    /// Os rótulos gravados (`ROTULO_DO_MOVEL`), um por móvel.
    gravados: Vec<(Id<Movel>, String)>,
    /// Os rótulos antigos gravados (`ROTULO_ANTIGO_DO_MOVEL`), um por móvel.
    antigos: Vec<(Id<Movel>, String)>,
    /// As janelas de marcenaria da prancha: `(vista, nome, móvel)`.
    vistas: Vec<(Id<DefinicaoDeVista>, String, Id<Movel>)>,
}

/// As pranchas de móvel do caderno que levam `ROTULO_DO_MOVEL`. O desenho de cada uma vem do mapa de quem chama.
fn rotulos_das_pranchas(
    projeto: VistaProjeto<'_>,
    desenhos: &BTreeMap<Id<Prancha>, &Desenho2D>,
    editadas: &BTreeSet<Id<Prancha>>,
) -> Vec<RotuloDaPrancha> {
    let mut lista = Vec::new();
    for (id_pr, prancha) in projeto.pranchas_em_ordem() {
        if caderno_da_prancha(&prancha.carimbo) != Some(TipoDeCaderno::Marcenaria) {
            continue;
        }
        let gravados = linhas_de_rotulos(prancha.carimbo.campos.get(CAMPO_ROTULO_DO_MOVEL));
        let editada = editadas.contains(&id_pr);
        let vistas = vistas_de_marcenaria(projeto, desenhos.get(&id_pr).copied());
        // Prancha de índice editada (sem `ROTULO_DO_MOVEL`) entra se leva janela de marcenaria: a vista colada nela troca
        // de título quando o móvel muda de número (M5b, correções 6, item 3).
        let indice_com_janela = editada && !vistas.is_empty();
        if gravados.is_empty() && !indice_com_janela {
            continue;
        }
        lista.push(RotuloDaPrancha {
            id: id_pr,
            nome: prancha.nome.clone(),
            editada,
            dono: dono_da_prancha(projeto, prancha),
            gravados,
            antigos: linhas_de_rotulos(prancha.carimbo.campos.get(CAMPO_ROTULO_ANTIGO_DO_MOVEL)),
            vistas,
        });
    }
    lista
}

/// O mapa do caderno: para cada móvel, os rótulos que alguma prancha do caderno levou (`ROTULO_DO_MOVEL`), sem repetir.
fn mapa_do_caderno(pranchas: &[RotuloDaPrancha]) -> BTreeMap<Id<Movel>, Vec<String>> {
    let mut mapa: BTreeMap<Id<Movel>, Vec<String>> = BTreeMap::new();
    for r in pranchas {
        for (m, rotulo) in &r.gravados {
            let lista = mapa.entry(*m).or_default();
            if !lista.contains(rotulo) {
                lista.push(rotulo.clone());
            }
        }
    }
    mapa
}

/// Os rótulos velhos de um móvel para uma prancha: os que o mapa do caderno tem para ele e os antigos gravados na
/// própria prancha, sem o de agora.
fn velhos_do_movel(
    mapa: &BTreeMap<Id<Movel>, Vec<String>>,
    r: &RotuloDaPrancha,
    movel: Id<Movel>,
    agora: &str,
) -> Vec<String> {
    let mut velhos: Vec<String> = Vec::new();
    let do_mapa = mapa.get(&movel).into_iter().flatten().cloned();
    let antigos = r
        .antigos
        .iter()
        .filter(|(m, _)| *m == movel)
        .map(|(_, t)| t.clone());
    for v in do_mapa.chain(antigos) {
        if v != agora && !velhos.contains(&v) {
            velhos.push(v);
        }
    }
    velhos
}

/// Os móveis que a prancha leva no rótulo, na ordem: o dono e os das janelas, sem repetir, só os que existem (têm
/// rótulo de agora).
fn moveis_do_rotulo(r: &RotuloDaPrancha, rotulos: &BTreeMap<Id<Movel>, String>) -> Vec<Id<Movel>> {
    let mut moveis: Vec<Id<Movel>> = Vec::new();
    for m in r
        .dono
        .into_iter()
        .chain(r.vistas.iter().map(|(_, _, m)| *m))
    {
        if rotulos.contains_key(&m) && !moveis.contains(&m) {
            moveis.push(m);
        }
    }
    moveis
}

/// O que a geração faz com as pranchas editadas de móvel que ficam (M5b, correções 4, item 5; correções 5a, itens 1 a
/// 3): os nomes novos das pranchas e das vistas, e para cada prancha o `ROTULO_DO_MOVEL` (um `uuid=rótulo` por móvel que
/// ela mostra, o dono primeiro) e o `ROTULO_ANTIGO_DO_MOVEL` (os antigos que ela ainda cita). `None` tira a chave.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Retitulos {
    pub pranchas: Vec<(Id<Prancha>, String)>,
    pub vistas: Vec<(Id<DefinicaoDeVista>, String)>,
    pub rotulos: Vec<(Id<Prancha>, Option<String>, Option<String>)>,
}

/// Calcula o [`Retitulos`] das pranchas preservadas. Uma vista que também está noutra prancha muda uma vez.
pub(super) fn retitulos_das_editadas(
    projeto: VistaProjeto<'_>,
    preservadas: &[Id<Prancha>],
    rotulos: &BTreeMap<Id<Movel>, String>,
) -> Retitulos {
    let editadas: BTreeSet<Id<Prancha>> = preservadas.iter().copied().collect();
    let desenhos = desenhos_por_prancha(projeto);
    let todas = rotulos_das_pranchas(projeto, &desenhos, &editadas);
    let mapa = mapa_do_caderno(&todas);
    let mut ajuste = Retitulos::default();
    // Uma vista de outra prancha que já mudou nesta geração leva o mesmo nome aqui, sem mudar de novo.
    let mut vistas_trocadas: BTreeMap<Id<DefinicaoDeVista>, String> = BTreeMap::new();
    for r in todas.iter().filter(|r| r.editada) {
        let mut nome = r.nome.clone();
        let mut mantidos: Vec<(Id<Movel>, String)> = Vec::new();
        let moveis = moveis_do_rotulo(r, rotulos);
        for &movel in &moveis {
            let novo = rotulos[&movel].as_str();
            let velhos = velhos_do_movel(&mapa, r, movel, novo);
            // Os nomes que a prancha mostra deste móvel, depois da troca: o da prancha (se é o dono) e os das vistas.
            let mut nomes: Vec<String> = Vec::new();
            if r.dono == Some(movel) {
                if let Some(trocado) = velhos
                    .iter()
                    .find_map(|v| nome_de_prancha_com_rotulo_novo(&nome, v, novo))
                    .filter(|t| cabe_no_nome(t))
                {
                    nome.clone_from(&trocado);
                    ajuste.pranchas.push((r.id, trocado));
                }
                nomes.push(nome.clone());
            }
            for (id_v, nome_v, _) in r.vistas.iter().filter(|(_, _, m)| *m == movel) {
                let atual = match vistas_trocadas.get(id_v) {
                    Some(trocado) => trocado.clone(),
                    None => match velhos
                        .iter()
                        .find_map(|v| vista_com_rotulo_novo(nome_v, v, novo))
                        .filter(|t| cabe_no_nome(t))
                    {
                        Some(trocado) => {
                            ajuste.vistas.push((*id_v, trocado.clone()));
                            vistas_trocadas.insert(*id_v, trocado.clone());
                            trocado
                        }
                        None => nome_v.clone(),
                    },
                };
                nomes.push(atual);
            }
            for velho in velhos {
                if nomes.iter().any(|n| cita(n, &velho, novo)) {
                    mantidos.push((movel, velho));
                }
            }
        }
        let linhas: Vec<(Id<Movel>, String)> =
            moveis.iter().map(|m| (*m, rotulos[m].clone())).collect();
        let novo_rotulos = (!linhas.is_empty()).then(|| texto_de_rotulos(&linhas));
        let novo_antigos = (!mantidos.is_empty()).then(|| texto_de_rotulos(&mantidos));
        let atual = projeto.obter(r.id);
        let gravado_rotulos = atual
            .and_then(|p| p.carimbo.campos.get(CAMPO_ROTULO_DO_MOVEL))
            .cloned();
        let gravado_antigos = atual
            .and_then(|p| p.carimbo.campos.get(CAMPO_ROTULO_ANTIGO_DO_MOVEL))
            .cloned();
        if novo_rotulos != gravado_rotulos || novo_antigos != gravado_antigos {
            ajuste.rotulos.push((r.id, novo_rotulos, novo_antigos));
        }
    }
    ajuste
}

/// A medida de uma vista de marcenaria numa janela de prancha editada (mm do modelo), a partir da caixa do que ela
/// desenha: 12 mm de papel embaixo para o título (sem a folga de 2 mm de [`caixa_da_janela`]). Quadro, sem acréscimo.
fn medida_na_janela(caixa: [f64; 4], conteudo: ConteudoDaMarcenaria, den: u32) -> [f64; 4] {
    let embaixo = match conteudo {
        ConteudoDaMarcenaria::QuadroDePecas { .. }
        | ConteudoDaMarcenaria::QuadroDeFerragens { .. } => 0.0,
        _ => ALTURA_DO_TITULO_MM,
    };
    [
        caixa[0],
        caixa[1] - embaixo * f64::from(den),
        caixa[2],
        caixa[3],
    ]
}

// ---------------------------------------------------------------------------------------
// Geração e aplicação
// ---------------------------------------------------------------------------------------

/// Ordem das folhas por área, da menor para a maior, sem repetição.
fn folhas_por_area(mut folhas: Vec<FormatoDaPrancha>) -> Vec<FormatoDaPrancha> {
    let area = |f: &FormatoDaPrancha| {
        let (l, a) = f.dimensoes();
        l * a
    };
    folhas.sort_by(|a, b| area(a).total_cmp(&area(b)));
    folhas.dedup();
    folhas
}

/// Um índice de prancha (sem vistas, na folha do índice), com o carimbo do caderno.
fn prancha_do_indice(
    nome: String,
    folha: FormatoDaPrancha,
    campos: &BTreeMap<String, String>,
    modelo: &ModeloDoCarimbo,
) -> PranchaPlanejada {
    PranchaPlanejada {
        nome,
        numero: 0,
        formato: folha,
        margens: MargensDaPrancha::nbr_10068(&folha),
        carimbo: carimbo_do_caderno(campos, modelo),
        vistas_indices: Vec::new(),
        incluir_quadros: false,
        em_linhas: true,
    }
}

/// Gera o plano do caderno dos móveis (função pura e determinística; não altera o projeto). Os móveis
/// são os de `selecao`, na ordem do caderno. Escala e folha automáticas pela faixa e pelas folhas das
/// opções; quadros em 1:1. Cada prancha leva o registro dos móveis (`MOVEIS_DO_CADERNO`): a digital de cada
/// móvel em todas as pranchas dele, e a dos sem prancha nas do índice (36 por prancha) ou, sem índice, nas
/// primeiras pranchas (até 35 a mais por prancha).
pub fn gerar_caderno_dos_moveis(
    projeto: &Projeto,
    opcoes: &OpcoesDoCadernoDosMoveis,
    selecao: &SelecaoDeMoveis,
    dados: &DadosDoCarimboDoCaderno,
) -> PlanoDoCadernoDosMoveis {
    let mut avisos = opcoes.avisos_de_carga.clone();
    let faixa = if faixa_valida(opcoes.faixa) {
        opcoes.faixa
    } else {
        avisos.push(
            "A faixa de escala do caderno dos móveis é inválida: usou-se a padrão (de 1:10 a 1:25)."
                .to_owned(),
        );
        faixa_padrao()
    };
    let folhas = if opcoes.folhas.is_empty() {
        folhas_padrao()
    } else {
        folhas_por_area(opcoes.folhas.clone())
    };
    let folhas = if folhas.is_empty() {
        folhas_padrao()
    } else {
        folhas
    };
    // A conta dos móveis (ordem, número, nome, ambiente, sem peça) é a de `moveis_do_caderno`, a mesma da tela.
    let base = moveis_do_caderno(projeto, selecao);
    let ordem: Vec<Id<Movel>> = base.iter().map(|m| m.movel).collect();

    let (campos, avisos_do_carimbo) = campos_do_caderno_sem_areas(projeto, &opcoes.fase, dados);
    avisos.extend(avisos_do_carimbo);
    // S4 (2ª revisão): o carimbo da empresa sem FASE nem OBSERVACOES não tem onde pôr o selo CONFERIR.
    if let Some(pacote) = &dados.carimbo_da_empresa
        && !super::nucleo::bloco_tem_atributo(&pacote.bloco, "FASE")
        && !super::nucleo::bloco_tem_atributo(&pacote.bloco, "OBSERVACOES")
    {
        avisos.push(
            "O carimbo da empresa não tem campo para o selo CONFERIR (nem FASE nem OBSERVACOES): as pranchas com pendência saem sem ele."
                .to_owned(),
        );
    }
    let carimbo_planejado = super::CarimboPlanejado {
        de_arquitetura: dados.carimbo_da_empresa.is_none(),
        pacote: dados
            .carimbo_da_empresa
            .clone()
            .unwrap_or_else(pacote_de_arquitetura),
        campos: campos.clone(),
    };
    let reserva = super::reserva_do_caderno(TipoDeCaderno::Marcenaria, &carimbo_planejado);
    let modelo: ModeloDoCarimbo = match &dados.carimbo_da_empresa {
        Some(pacote) => ModeloDoCarimbo::Bloco {
            nome: pacote.nome().to_owned(),
        },
        None => ModeloDoCarimbo::AxiordosPadrao,
    };

    // O índice: uma linha por móvel da ordem (sem peça também), em pranchas da menor folha. Quantas
    // linhas cabem numa prancha, e quantas pranchas: `ceil(móveis / linhas)`.
    let folha_do_indice = folhas[0];
    let indice_ativo = opcoes.incluir_indice && !ordem.is_empty();
    let linhas_do_indice = linhas_por_folha(&folha_do_indice, reserva);
    let pranchas_de_indice = if indice_ativo {
        ordem.len().div_ceil(linhas_do_indice)
    } else {
        0
    };
    let nomes_do_indice: Vec<String> = (0..pranchas_de_indice)
        .map(nome_da_prancha_do_indice)
        .collect();
    // Os rótulos saem de todos os móveis do projeto (ver `rotulos_de_todos`).
    let rotulos = rotulos_de_todos(projeto);

    let mut vistas: Vec<VistaPlanejada> = Vec::new();
    let mut pranchas: Vec<PranchaPlanejada> = Vec::new();
    let mut moveis_no_caderno: Vec<MovelNoCaderno> = Vec::new();
    let mut pranchas_por_movel: BTreeMap<Id<Movel>, Vec<String>> = BTreeMap::new();
    let mut nao_cabem: Vec<VistaQueNaoCabe> = Vec::new();
    // Os avisos de escala e de móvel saem depois dos do carimbo, na ordem de `PlanoDoCaderno::avisos`.
    let mut avisos_de_escala: Vec<String> = Vec::new();
    let mut avisos_dos_moveis: Vec<String> = Vec::new();

    // As pranchas do índice vêm primeiro (na menor folha), sem vistas, antes de qualquer prancha de móvel.
    for nome in &nomes_do_indice {
        pranchas.push(prancha_do_indice(
            nome.clone(),
            folha_do_indice,
            &campos,
            &modelo,
        ));
    }

    for (movel, entrada_base) in ordem.iter().zip(base) {
        let rotulo = rotulos.get(movel).cloned().unwrap_or_default();
        let sem = entrada_base.sem_pecas;
        let mut entrada = entrada_base;
        if sem {
            moveis_no_caderno.push(entrada);
            continue;
        }
        let (cands, grupos) = candidatas_do_movel(projeto, *movel, &rotulo, opcoes);
        if cands.is_empty() {
            moveis_no_caderno.push(entrada);
            continue;
        }
        let autos: Vec<usize> = cands
            .iter()
            .enumerate()
            .filter(|(_, c)| c.modo == Modo::Automatica)
            .map(|(i, _)| i)
            .collect();
        let mut medidas = Medidas {
            projeto,
            movel: *movel,
            cands: &cands,
            memo: BTreeMap::new(),
        };
        let escolha = escolher_automatica(&mut medidas, &autos, &folhas, faixa, reserva);
        if escolha.fallback {
            avisos_de_escala.push(match vista_de_folha_fixa_que_limita(&mut medidas, &autos, faixa, reserva) {
                Some((i, folha_fixa)) => format!(
                    "{rotulo}: a vista {} não cabe, de 1:{} a 1:{}, na folha {} escolhida; a escala do móvel desceu para 1:{}.",
                    TipoDaVista::DetalheDeMarcenaria {
                        movel: *movel,
                        conteudo: cands[i].conteudo,
                    }
                    .rotulo()
                    .to_lowercase(),
                    faixa.teto,
                    faixa.piso,
                    folha_fixa.rotulo(),
                    escolha.den
                ),
                None => format!(
                    "{rotulo}: nem a folha {} comporta as vistas de 1:{} a 1:{}; a escala desceu para 1:{}.",
                    escolha.folha.rotulo(),
                    faixa.teto,
                    faixa.piso,
                    escolha.den
                ),
            });
        }
        let finais = escolher_vistas(&mut medidas, &cands, &escolha, &folhas, reserva);
        // Um aviso por ficha que desceu além de 1:10 (D8, M7b), junto dos de escala. A folha da ficha é a
        // fixa pedida ou a maior (a que a escolha usou).
        for f in finais.iter().flatten().filter(|f| f.desceu) {
            let peca = f
                .nome
                .strip_prefix(format!("{rotulo}: ").as_str())
                .unwrap_or(&f.nome);
            avisos_de_escala.push(format!(
                "{rotulo}: a {peca} não cabe de 1:{} a 1:{} na folha {}; a escala dela desceu para 1:{}.",
                FAIXA_DA_FICHA.teto,
                FAIXA_DA_FICHA.piso,
                f.folha.rotulo(),
                f.den
            ));
        }
        if let Some(aviso) = aviso_do_movel(projeto, *movel, &rotulo, &cands, &finais) {
            avisos_dos_moveis.push(aviso);
        }
        let blocos = blocos_do_movel(&grupos, &finais, reserva);
        for (p, (indices, folha)) in pranchas_do_movel(&finais, blocos, reserva)
            .into_iter()
            .enumerate()
        {
            let nome = if p == 0 {
                rotulo.clone()
            } else {
                format!("{rotulo} ({})", p + 1)
            };
            let mut no_plano = Vec::new();
            for &i in &indices {
                let Some(f) = finais.get(i).and_then(Option::as_ref) else {
                    continue;
                };
                vistas.push(VistaPlanejada {
                    definicao: DefinicaoDeVista {
                        nome: f.nome.clone(),
                        tipo: TipoDaVista::DetalheDeMarcenaria {
                            movel: *movel,
                            conteudo: f.conteudo,
                        },
                        escala: EscalaDaVista::nova(f.den).unwrap_or(EscalaDaVista::PADRAO),
                    },
                    etiquetas: EtiquetasDeComodo::Ambiente,
                });
                no_plano.push(vistas.len() - 1);
            }
            let mut carimbo = carimbo_do_caderno(&campos, &modelo);
            // O rótulo com que a prancha do móvel sai (M5b, correções 4, item 5; correções 5a, item 2): `uuid=rótulo`, o
            // do dono. Fora do registro, que é o dos campos.
            carimbo.campos.insert(
                CAMPO_ROTULO_DO_MOVEL.to_owned(),
                format!("{movel}={rotulo}"),
            );
            let nao_cabe = indices
                .iter()
                .filter_map(|&i| finais.get(i).and_then(Option::as_ref))
                .find(|f| !f.cabe);
            if let Some(f) = nao_cabe {
                carimbo.campos.insert(
                    TipoDeCaderno::Marcenaria.campo_nao_cabe().to_owned(),
                    f.nome.clone(),
                );
                if f.fixa {
                    carimbo.campos.insert(
                        TipoDeCaderno::Marcenaria.campo_nao_cabe_fixa().to_owned(),
                        "sim".to_owned(),
                    );
                }
                if f.folha_fixa {
                    carimbo.campos.insert(
                        CAMPO_NAO_CABE_FOLHA_FIXA_MOVEIS.to_owned(),
                        "sim".to_owned(),
                    );
                }
                nao_cabem.push(VistaQueNaoCabe {
                    movel: Some(*movel),
                    prancha: nome.clone(),
                    vista: f.nome.clone(),
                    fixa: f.fixa,
                    quadro: f.conteudo.e_quadro(),
                    folha_fixa: f.folha_fixa,
                    editada: false,
                    folha: folha.rotulo(),
                    escala: Some(f.den),
                });
            }
            pranchas_por_movel
                .entry(*movel)
                .or_default()
                .push(nome.clone());
            entrada.pranchas.push(pranchas.len());
            pranchas.push(PranchaPlanejada {
                nome,
                numero: 0,
                formato: folha,
                margens: MargensDaPrancha::nbr_10068(&folha),
                carimbo,
                vistas_indices: no_plano,
                incluir_quadros: false,
                em_linhas: true,
            });
        }
        moveis_no_caderno.push(entrada);
    }

    // O registro de cada prancha: quem tem prancha (em todas as pranchas dele). Depois os móveis sem prancha
    // (sem peças, ou sem vista ligada): com índice, vão ao registro da prancha de índice da mesma tabela (até
    // `linhas_do_indice` por prancha); sem índice, às primeiras pranchas. Nenhuma passa de `CAPACIDADE_DO_REGISTRO`.
    let sem_prancha: Vec<Id<Movel>> = moveis_no_caderno
        .iter()
        .filter(|m| m.pranchas.is_empty())
        .map(|m| m.movel)
        .collect();
    let mut no_registro: Vec<Vec<Id<Movel>>> = vec![Vec::new(); pranchas.len()];
    // Cada prancha do móvel leva a digital dele (M5b, correções 2, item 1): a de todas as pranchas dele.
    for m in &moveis_no_caderno {
        for &k in &m.pranchas {
            no_registro[k].push(m.movel);
        }
    }
    let mut resto: &[Id<Movel>] = &sem_prancha;
    let (alvos, teto_por_prancha) = if indice_ativo {
        (pranchas_de_indice, linhas_do_indice)
    } else {
        (no_registro.len(), usize::MAX)
    };
    for da_prancha in no_registro.iter_mut().take(alvos) {
        let teto = teto_por_prancha.min(CAPACIDADE_DO_REGISTRO);
        let cabem = teto.saturating_sub(da_prancha.len()).min(resto.len());
        da_prancha.extend_from_slice(&resto[..cabem]);
        resto = &resto[cabem..];
    }
    if !resto.is_empty() {
        avisos.push(if indice_ativo {
            format!(
                "{} móvel(is) sem prancha não couberam no registro do índice.",
                resto.len()
            )
        } else {
            format!(
                "{} móvel(is) sem prancha não entraram na conferência do PDF final: ligue o índice.",
                resto.len()
            )
        });
    }
    let digitais = digitais_dos_moveis(projeto, &ordem);
    for (pp, da_prancha) in pranchas.iter_mut().zip(&no_registro) {
        if da_prancha.is_empty() {
            continue;
        }
        let textos: Vec<String> = da_prancha
            .iter()
            .map(|m| {
                format!(
                    "{}:{}",
                    m.uuid(),
                    digitais.get(m).map_or("", String::as_str)
                )
            })
            .collect();
        for (k, bloco) in textos.chunks(MAX_MOVEIS_NO_REGISTRO).enumerate() {
            let chave = if k == 0 {
                CAMPO_MOVEIS_DO_CADERNO.to_owned()
            } else {
                format!("{CAMPO_MOVEIS_DO_CADERNO}_{}", k + 1)
            };
            pp.carimbo.campos.insert(chave, bloco.join(","));
        }
    }

    // Avisos: os do carimbo, depois os de escala que desceu, e um por móvel (o do índice vem por último).
    avisos.extend(avisos_de_escala);
    avisos.extend(avisos_dos_moveis);

    // Pendências do plano: para os móveis da seleção (inclusive os sem peça).
    let pendencias = pendencias_dos_moveis(
        projeto,
        &ordem,
        &pranchas_por_movel,
        &nao_cabem,
        NOME_DO_INDICE,
    );
    let tem_conferir = !pendencias.is_empty();
    if tem_conferir {
        for pp in pranchas.iter_mut() {
            pp.carimbo
                .campos
                .insert("OBSERVACOES".to_owned(), CARIMBO_PENDENCIA.to_owned());
        }
    }
    for (k, pp) in pranchas.iter_mut().enumerate() {
        pp.numero = k as u32 + 1;
    }

    let mut plano = PlanoDoCadernoDosMoveis {
        plano: PlanoDoCaderno {
            vistas,
            pranchas,
            pendencias,
            tem_carimbo_conferir: tem_conferir,
            carimbo: carimbo_planejado,
            avisos,
        },
        moveis: moveis_no_caderno,
        rotulos: rotulos.clone(),
        pranchas_de_indice,
        avisos_omitidos: 0,
    };
    let do_indice = avisos_das_folhas_do_indice(projeto, &plano, &rotulos);
    plano.plano.avisos.extend(do_indice);
    if plano.plano.avisos.len() > TETO_DE_AVISOS {
        plano.avisos_omitidos = plano.plano.avisos.len() - TETO_DE_AVISOS;
        plano.plano.avisos.truncate(TETO_DE_AVISOS);
    }
    plano
}

/// Os avisos de "Folhas" do índice que não couberam na coluna: a lista de M-n do móvel foi cortada.
/// Vazio se o plano não tem índice. As colunas e os números M-n são os mesmos que o desenho do índice usa.
fn avisos_das_folhas_do_indice(
    projeto: &Projeto,
    plano: &PlanoDoCadernoDosMoveis,
    rotulos: &BTreeMap<Id<Movel>, String>,
) -> Vec<String> {
    let Some(folha) = plano.plano.pranchas.first().map(|p| p.formato) else {
        return Vec::new();
    };
    if plano.pranchas_de_indice == 0 {
        return Vec::new();
    }
    let numeros = numeros_planejados(projeto.vista(), TipoDeCaderno::Marcenaria, &plano.plano);
    let m_da_prancha = m_das_pranchas(&numeros);
    let largura = colunas_do_indice(&folha)[COLUNA_DAS_FOLHAS].1 - FOLGA_DA_CELULA_DO_INDICE_MM;
    avisos_das_folhas_que_nao_cabem(&plano.moveis, &m_da_prancha, largura, rotulos)
}

/// Um aviso por móvel cuja lista de folhas (M-n) não cabe na coluna `largura` (mm de papel), com o
/// rótulo do móvel. Móvel sem peça não tem lista.
fn avisos_das_folhas_que_nao_cabem(
    moveis: &[MovelNoCaderno],
    m_da_prancha: &[usize],
    largura: f64,
    rotulos: &BTreeMap<Id<Movel>, String>,
) -> Vec<String> {
    moveis
        .iter()
        .filter(|m| !m.sem_pecas)
        .filter(|m| {
            let texto = texto_das_folhas(m, m_da_prancha);
            cortar(&texto, ALTURA_DO_TEXTO_DO_INDICE_MM, largura).1
        })
        .map(|m| {
            let rotulo = rotulos.get(&m.movel).cloned().unwrap_or_default();
            format!("Índice: as folhas do móvel {rotulo} não couberam na coluna.")
        })
        .collect()
}

/// Aplica o plano do caderno dos móveis ao projeto, em uma só transação (um passo de desfazer). Devolve
/// também o registro dela. Na regeneração, vale o que vale para qualquer caderno: as pranchas editadas
/// são preservadas. O quadro de cada prancha do índice é calculado antes da transação, com o projeto de agora.
pub fn aplicar_caderno_dos_moveis(
    projeto: &mut Projeto,
    plano: &PlanoDoCadernoDosMoveis,
) -> Result<(ResultadoAplicacao, modelo::Registro), modelo::Erro> {
    let papel_do_indice = desenhar_indice(projeto, plano);
    aplicar_caderno_com_rotulos(
        projeto,
        TipoDeCaderno::Marcenaria,
        &plano.plano,
        |k, _| papel_do_indice.get(k).cloned().unwrap_or_default(),
        (0.0, 0.0),
        Some(&plano.rotulos),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    /// M5b, correções 5a, item 2: a linha `uuid=rótulo` separa no PRIMEIRO `=`; linha que não se entende sai.
    #[test]
    fn linhas_de_rotulo_separam_no_primeiro_igual_e_ignoram_o_que_nao_se_entende() {
        let a = Id::<Movel>::de_uuid(Uuid::from_u128(1));
        let b = Id::<Movel>::de_uuid(Uuid::from_u128(2));
        let texto =
            format!("{a}=A-01 Armário\nsem igual\n{b}=A-02 = Torre\n={a}\nnao-uuid=A-03\n{b}=");
        let lidas = linhas_de_rotulos(Some(&texto));
        assert_eq!(
            lidas,
            vec![
                (a, "A-01 Armário".to_owned()),
                (b, "A-02 = Torre".to_owned())
            ]
        );
        assert!(linhas_de_rotulos(None).is_empty());
        assert_eq!(
            texto_de_rotulos(&lidas),
            format!("{a}=A-01 Armário\n{b}=A-02 = Torre")
        );
    }

    #[test]
    fn digital_muda_com_a_versao_do_desenho() {
        let p = Projeto::novo("t");
        let pecas = PecasPorMovel::de(&p);
        let m = Id::<Movel>::novo();
        let atual = digital_com_versao(&p, &pecas, m, VERSAO_DO_DESENHO);
        assert_eq!(atual, digital_com_versao(&p, &pecas, m, VERSAO_DO_DESENHO));
        assert_ne!(
            atual,
            digital_com_versao(&p, &pecas, m, VERSAO_DO_DESENHO + 1)
        );
    }

    #[test]
    fn cita_pega_o_numero_velho_so_como_palavra_inteira() {
        // Velho "A-01 Armário", novo "A-05 Armário" (o número mudou): a tabela de M5b, correções 5b, item 1.
        let (velho, novo) = ("A-01 Armário", "A-05 Armário");
        assert!(cita("A-01: vista frontal", velho, novo));
        assert!(cita("Corte A-01", velho, novo));
        assert!(!cita("A-012", velho, novo));
        assert!(!cita("BA-01", velho, novo));
        assert!(!cita("A-05 Armário: externa", velho, novo));
        assert!(!cita("vista frontal", velho, novo));
        // O rótulo novo sai antes da conta: o número velho depois dele ainda conta.
        assert!(cita("A-05 Armário, A-01", velho, novo));
        // "A DEFINIR" não tem número, então não cita por número.
        assert!(!cita("A DEFINIR: vista", "A DEFINIR Armário", novo));
        // Número igual, só o nome mudou: vale só o rótulo inteiro.
        assert!(!cita("A-01: vista", velho, "A-01 Armário alto"));
    }

    #[test]
    fn faixa_valida_exige_escala_normalizada_dentro() {
        assert!(faixa_valida(faixa_padrao()));
        assert!(!faixa_valida(FaixaDeEscala { teto: 0, piso: 25 }));
        assert!(!faixa_valida(FaixaDeEscala { teto: 30, piso: 25 }));
        assert!(!faixa_valida(FaixaDeEscala { teto: 3, piso: 4 }));
    }

    #[test]
    fn folhas_padrao_sao_a3_a2_a1() {
        let folhas = folhas_padrao();
        assert_eq!(folhas.len(), 3);
        assert_eq!(folhas[0], FormatoDaPrancha::A3_PAISAGEM);
    }

    fn aviso(codigo: CodigoDeAviso, mensagem: &str) -> AvisoDaVista {
        AvisoDaVista {
            codigo,
            objeto: None,
            mensagem: mensagem.to_owned(),
        }
    }

    fn vista_final(conteudo: ConteudoDaMarcenaria, avisos: Vec<AvisoDaVista>) -> Final {
        Final {
            conteudo,
            nome: String::new(),
            den: 20,
            folha: FormatoDaPrancha::A3_PAISAGEM,
            cabe: true,
            fixa: false,
            folha_fixa: false,
            desceu: false,
            tamanho: (100.0, 80.0),
            avisos,
            baloes: BTreeSet::new(),
        }
    }

    fn candidata(nome: &str, conteudo: ConteudoDaMarcenaria) -> Candidata {
        Candidata {
            conteudo,
            nome: nome.to_owned(),
            modo: Modo::Automatica,
            folha_cfg: FolhaPedida::Automatica,
        }
    }

    #[test]
    fn lista_de_vistas_com_mais_de_seis_corta_e_diz_quantas_sobraram() {
        let rotulos: Vec<String> = (1..=6).map(|n| format!("ficha da peça {n}")).collect();
        assert_eq!(
            lista_de_vistas(&rotulos),
            "ficha da peça 1, ficha da peça 2, ficha da peça 3, ficha da peça 4, ficha da peça 5 e ficha da peça 6"
        );
        let sete: Vec<String> = (1..=7).map(|n| format!("ficha da peça {n}")).collect();
        assert_eq!(
            lista_de_vistas(&sete),
            "ficha da peça 1, ficha da peça 2, ficha da peça 3, ficha da peça 4, ficha da peça 5, ficha da peça 6 e mais 1"
        );
    }

    #[test]
    fn juntar_e_monta_a_lista_de_rotulos() {
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<String>>();
        assert_eq!(juntar_e(&s(&[])), "");
        assert_eq!(juntar_e(&s(&["externa"])), "externa");
        assert_eq!(juntar_e(&s(&["externa", "corte"])), "externa e corte");
        assert_eq!(
            juntar_e(&s(&["externa", "interna A", "corte"])),
            "externa, interna A e corte"
        );
    }

    /// Aviso por móvel: a mesma mensagem em duas vistas sai uma vez, com as duas; `DadoADefinir` não
    /// entra; a ordem é a das vistas. Sem chapa no projeto (o móvel não existe), não há parte de balão.
    #[test]
    fn aviso_do_movel_junta_vistas_com_a_mesma_mensagem_e_deixa_de_fora_o_dado_a_definir() {
        let projeto = Projeto::novo("teste");
        let movel = Id::<Movel>::novo();
        let cands = vec![
            candidata("A-01 Armário: externa", ConteudoDaMarcenaria::Externa),
            candidata(
                "A-01 Armário: interna",
                ConteudoDaMarcenaria::Interna { trecho: 0 },
            ),
            candidata(
                "A-01 Armário: corte",
                ConteudoDaMarcenaria::Corte {
                    trecho: 0,
                    posicao: None,
                },
            ),
        ];
        let finais = vec![
            Some(vista_final(
                ConteudoDaMarcenaria::Externa,
                vec![aviso(CodigoDeAviso::LinhaNaoOcultada, "peça inclinada")],
            )),
            Some(vista_final(
                ConteudoDaMarcenaria::Interna { trecho: 0 },
                vec![aviso(CodigoDeAviso::LinhaNaoOcultada, "peça inclinada")],
            )),
            Some(vista_final(
                ConteudoDaMarcenaria::Corte {
                    trecho: 0,
                    posicao: None,
                },
                vec![
                    aviso(CodigoDeAviso::DadoADefinir, "dado a definir"),
                    aviso(CodigoDeAviso::CotasIncompletas, "cota fora"),
                ],
            )),
        ];
        assert_eq!(
            aviso_do_movel(&projeto, movel, "A-01 Armário", &cands, &finais).as_deref(),
            Some("A-01 Armário: externa e interna: peça inclinada; corte: cota fora.")
        );
    }

    /// Mensagens reais de vista terminam em ponto. Juntadas com "; ", cada uma perde o ponto e o aviso
    /// termina com um ponto só (revisão 1 da parte B, item 3).
    #[test]
    fn aviso_do_movel_com_mensagens_de_vista_que_terminam_em_ponto() {
        let projeto = Projeto::novo("teste");
        let movel = Id::<Movel>::novo();
        let cands = vec![
            candidata("A-01 Armário: externa", ConteudoDaMarcenaria::Externa),
            candidata(
                "A-01 Armário: corte",
                ConteudoDaMarcenaria::Corte {
                    trecho: 0,
                    posicao: None,
                },
            ),
        ];
        let finais = vec![
            Some(vista_final(
                ConteudoDaMarcenaria::Externa,
                vec![aviso(
                    CodigoDeAviso::LinhaNaoOcultada,
                    "2 peça(s) inclinada(s) ou com recorte especial não escondem o que está atrás: confira as linhas da vista externa.",
                )],
            )),
            Some(vista_final(
                ConteudoDaMarcenaria::Corte {
                    trecho: 0,
                    posicao: None,
                },
                vec![aviso(
                    CodigoDeAviso::LimiteDeTrabalho,
                    "O desenho da vista do corte passou do limite de cálculo.",
                )],
            )),
        ];
        let texto =
            aviso_do_movel(&projeto, movel, "A-01 Armário", &cands, &finais).expect("aviso");
        assert_eq!(
            texto,
            "A-01 Armário: externa: 2 peça(s) inclinada(s) ou com recorte especial não escondem o que está atrás: confira as linhas da vista externa; corte: O desenho da vista do corte passou do limite de cálculo."
        );
        assert!(!texto.contains(".;"), "{texto}");
        assert!(texto.ends_with('.') && !texto.ends_with(".."), "{texto}");
    }

    /// Item 5 (revisão 1, parte B): a lista de folhas que a coluna "Folhas" corta gera o aviso do índice com
    /// o rótulo do móvel. Oito folhas com furo não cabem em 47 mm (a coluna de 50 mm menos a folga); as
    /// três da conta do contrato ("M-02, M-05 a M-07, M-09") cabem.
    #[test]
    fn folhas_do_indice_que_nao_cabem_geram_aviso() {
        let movel = Id::<Movel>::novo();
        let entrada = |pranchas: Vec<usize>| MovelNoCaderno {
            movel,
            numero: "A-01".to_owned(),
            nome: "Armário".to_owned(),
            ambiente: "Cozinha".to_owned(),
            sem_pecas: false,
            pranchas,
        };
        let rotulos = BTreeMap::from([(movel, "A-01 Armário".to_owned())]);
        let largura = COLUNAS_DO_INDICE[COLUNA_DAS_FOLHAS].1 - FOLGA_DA_CELULA_DO_INDICE_MM;
        assert_eq!(largura, 47.0);

        let m_com_furos: Vec<usize> = (0..8).map(|k| 2 + 2 * k).collect();
        let cortado = avisos_das_folhas_que_nao_cabem(
            &[entrada((0..8).collect())],
            &m_com_furos,
            largura,
            &rotulos,
        );
        assert_eq!(
            cortado,
            vec!["Índice: as folhas do móvel A-01 Armário não couberam na coluna.".to_owned()]
        );

        let tres_grupos = vec![2, 5, 6, 7, 9];
        let cabe = avisos_das_folhas_que_nao_cabem(
            &[entrada(vec![0, 1, 2, 3, 4])],
            &tres_grupos,
            largura,
            &rotulos,
        );
        assert!(cabe.is_empty(), "{cabe:?}");
        assert_eq!(
            texto_das_folhas(&entrada(vec![0, 1, 2, 3, 4]), &tres_grupos),
            "M-02, M-05 a M-07, M-09"
        );
    }

    #[test]
    fn aviso_do_movel_sem_nada_a_dizer_nao_sai() {
        let projeto = Projeto::novo("teste");
        let movel = Id::<Movel>::novo();
        let cands = vec![candidata(
            "A-01 Armário: externa",
            ConteudoDaMarcenaria::Externa,
        )];
        let finais = vec![Some(vista_final(ConteudoDaMarcenaria::Externa, Vec::new()))];
        assert_eq!(
            aviso_do_movel(&projeto, movel, "A-01 Armário", &cands, &finais),
            None
        );
        // Vista que não entrou no plano (sem caixa) não gera aviso.
        assert_eq!(
            aviso_do_movel(&projeto, movel, "A-01 Armário", &cands, &[None]),
            None
        );
    }
}
