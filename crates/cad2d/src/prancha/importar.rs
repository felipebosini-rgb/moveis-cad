//! Importar o carimbo da empresa de um DXF (etapa 6D, parte B).
//!
//! [`importar_carimbo_dxf`] lê um DXF (bytes) e devolve os **candidatos a carimbo**, para a tela
//! mostrar a lista, o casamento das etiquetas e deixar o usuário escolher:
//!
//! - cada **bloco nomeado** com definição de atributo (ATTDEF) é um candidato (blocos anônimos,
//!   vazios e os dois espaços `*Model_Space`/`*Paper_Space` não são);
//! - o arquivo salvo por **WBLOCK** (ATTDEFs soltos no espaço do modelo) é **um** candidato: o
//!   espaço do modelo vira o bloco, o ponto de inserção é o `$INSBASE` e o nome sai do nome do
//!   arquivo (limpo);
//! - sem ATTDEF em lugar nenhum o arquivo ainda é aceito, com o aviso "carimbo sem campos": o
//!   espaço do modelo (se tem desenho) e os blocos nomeados com desenho viram candidatos.
//!
//! Cada candidato é um [`PacoteDoCarimbo`]: o bloco, os blocos aninhados que ele usa (teto de
//! profundidade e corte de ciclo), as camadas, os tipos de linha e os estilos de texto de que as
//! entidades dependem, tudo **já em milímetros** (conversão pelo `$INSUNITS`: polegada 25,4; pé
//! 304,8; cm 10; m 1000; jarda 914,4; dm 100; sem unidade ou unidade sem sentido para um carimbo,
//! mm com aviso). Fica de fora, com aviso: imagem, XREF, OLE (o leitor já os recusa), cota e
//! janela dentro do carimbo e, se a unidade não é mm, as entidades "guardadas" (ELLIPSE, SPLINE...:
//! não há como escalar o que o programa não interpreta).
//!
//! # As etiquetas
//!
//! Cada ATTDEF do bloco vira um [`CampoImportado`] com o casamento sugerido: a etiqueta, sem caixa,
//! sem acento e só com letras e números, é comparada com a de cada [`CampoAutomatico`] e com a
//! lista de apelidos ([`APELIDOS_DAS_ETIQUETAS`]). Quem não casa fica "preenchido à mão" (campo
//! livre). O usuário pode trocar cada casamento ([`DestinoDoCampo`]); **ao aplicar**,
//! [`PacoteDoCarimbo::com_destinos`] **reescreve a etiqueta** do ATTDEF para a do campo automático
//! escolhido (o formato do projeto não muda: o carimbo de bloco já casa pela etiqueta exata) e deixa
//! as livres com a etiqueta de origem (vazia vira `CAMPO_n`; a que coincidiria com a de um campo
//! automático ganha `_A_MAO`). Duas etiquetas para o mesmo campo automático são permitidas: as duas
//! recebem o valor.
//!
//! # Hostis
//!
//! Arquivo acima de [`MAX_BYTES_DO_DXF_DO_CARIMBO`], com entidades demais, binário, truncado: erro
//! em português. Bloco recursivo: o INSERT que fecha o ciclo é cortado com aviso. Bloco que se
//! expande em milhões de entidades por aninhamento: o candidato é recusado. Medida absurda ou
//! número que não é finito depois da conversão: o candidato é recusado. Carimbo maior que um A0:
//! aviso.

use std::collections::{HashMap, HashSet};
use std::fmt;

use modelo::{
    Bloco, Camada, CampoAutomatico, Documento2D, Entidade2D, EstiloTexto, Forma2D, Insercao,
    Ponto2D, TipoLinha, Vetor3D,
};

use super::carimbo::NOME_DO_BLOCO_PADRAO;
use crate::comandos::transformacao::{Similaridade, transformar_forma};
use crate::dxf::{ErroDxf, OpcoesLeitura, ler_dxf_com};

/// Teto do tamanho do arquivo (bytes).
pub const MAX_BYTES_DO_DXF_DO_CARIMBO: usize = 32 * 1024 * 1024;
/// Teto de entidades do arquivo lido (modelo, blocos e folhas).
pub const MAX_ENTIDADES_DO_DXF_DO_CARIMBO: usize = 400_000;
/// Teto de entidades de um candidato (o bloco e os que ele usa).
pub const MAX_ENTIDADES_DO_CARIMBO: usize = 50_000;
/// Teto de profundidade de blocos aninhados (o carimbo é o nível 0).
pub const MAX_PROFUNDIDADE_DE_BLOCOS: usize = 8;
/// Teto de entidades do carimbo **expandido** (cada inserção conta o bloco que ela repete): pega o
/// aninhamento que multiplica (10 inserções de 10 inserções de...).
pub const MAX_ENTIDADES_EXPANDIDAS: usize = 200_000;
/// Teto de candidatos oferecidos.
pub const MAX_CANDIDATOS: usize = 50;
/// Teto de definições de atributo de um carimbo.
pub const MAX_ATRIBUTOS_DO_CARIMBO: usize = 200;
/// Tamanho que o carimbo importado pode ter, em mm, antes de o candidato ser recusado como absurdo.
pub const MAX_MEDIDA_DO_CARIMBO_MM: f64 = 1.0e7;
/// Maior lado de papel da série A (um A0 paisagem): acima disso, aviso.
const LADO_MAIOR_DO_A0_MM: f64 = 1189.0;
/// Teto de caracteres da etiqueta de um campo livre.
const MAX_CARACTERES_DA_ETIQUETA: usize = 64;
/// Avisos do leitor repassados no máximo.
const MAX_AVISOS_DO_LEITOR: usize = 20;

/// Os apelidos comuns, nos carimbos brasileiros, das etiquetas dos campos automáticos. A chave é
/// a etiqueta **como o casamento a vê** (maiúsculas, sem acento, sem separadores: `NOME_PROJETO` e
/// `Nome do Projeto` viram `NOMEPROJETO` e `NOMEDOPROJETO`). A lista é curta de propósito: uma
/// etiqueta ambígua (`DESCRICAO`, `DESENHO`, `PROJETISTA`, `RT`) fica "à mão" para o usuário
/// decidir.
pub const APELIDOS_DAS_ETIQUETAS: &[(&str, CampoAutomatico)] = &[
    ("OBRA", CampoAutomatico::Projeto),
    ("NOMEOBRA", CampoAutomatico::Projeto),
    ("NOMEDAOBRA", CampoAutomatico::Projeto),
    ("NOMEPROJETO", CampoAutomatico::Projeto),
    ("NOMEDOPROJETO", CampoAutomatico::Projeto),
    ("PROPRIETARIO", CampoAutomatico::Cliente),
    ("CONTRATANTE", CampoAutomatico::Cliente),
    ("NOMECLIENTE", CampoAutomatico::Cliente),
    ("NOMEDOCLIENTE", CampoAutomatico::Cliente),
    ("LOCAL", CampoAutomatico::Endereco),
    ("LOCALIZACAO", CampoAutomatico::Endereco),
    ("ENDERECOOBRA", CampoAutomatico::Endereco),
    ("ENDERECODAOBRA", CampoAutomatico::Endereco),
    ("RESPTECNICO", CampoAutomatico::Responsavel),
    ("RESPONSAVELTECNICO", CampoAutomatico::Responsavel),
    ("AUTOR", CampoAutomatico::Responsavel),
    ("DT", CampoAutomatico::Data),
    ("DATAEMISSAO", CampoAutomatico::Data),
    ("DATADEEMISSAO", CampoAutomatico::Data),
    ("EMISSAO", CampoAutomatico::Data),
    ("ESC", CampoAutomatico::EscalaDasVistas),
    ("ESCALAS", CampoAutomatico::EscalaDasVistas),
    ("PRANCHA", CampoAutomatico::Folha),
    ("FOLHAS", CampoAutomatico::Folha),
    ("REV", CampoAutomatico::Revisao),
    ("CONTEUDO", CampoAutomatico::Titulo),
    ("ASSUNTO", CampoAutomatico::Titulo),
];

// ---------------------------------------------------------------------------------------
// Tipos
// ---------------------------------------------------------------------------------------

/// Opções da importação. O padrão serve para o uso comum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcoesDaImportacao {
    /// O nome do arquivo (com ou sem pasta e extensão): dá o nome do bloco do WBLOCK.
    pub nome_do_arquivo: Option<String>,
    pub max_bytes: usize,
    pub max_entidades: usize,
    pub max_profundidade: usize,
    pub max_expandidas: usize,
    /// Só o bloco com este nome (limpo, sem diferença de caixa) é oferecido, e ele não conta no
    /// teto de [`MAX_CANDIDATOS`]: é como o carimbo da empresa gravado é relido pelo nome.
    pub so_o_bloco: Option<String>,
}

impl Default for OpcoesDaImportacao {
    fn default() -> Self {
        OpcoesDaImportacao {
            nome_do_arquivo: None,
            max_bytes: MAX_BYTES_DO_DXF_DO_CARIMBO,
            max_entidades: MAX_ENTIDADES_DO_DXF_DO_CARIMBO,
            max_profundidade: MAX_PROFUNDIDADE_DE_BLOCOS,
            max_expandidas: MAX_ENTIDADES_EXPANDIDAS,
            so_o_bloco: None,
        }
    }
}

/// Por que o arquivo não pôde ser importado. A mensagem (`Display`) é em português.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErroDoCarimbo {
    /// O DXF não foi lido (binário, vazio, truncado, número inválido...).
    Dxf(ErroDxf),
    /// O arquivo passa do teto de tamanho.
    ArquivoGrande { bytes: usize, maximo: usize },
    /// O arquivo tem entidades demais.
    EntidadesDemais { total: usize, maximo: usize },
    /// Nenhum bloco, nem o espaço do modelo, serve de carimbo (a razão em texto).
    SemCarimbo(String),
    /// Os destinos dos campos não são um por definição de atributo.
    DestinosNaoConferem { esperados: usize, recebidos: usize },
}

impl fmt::Display for ErroDoCarimbo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoCarimbo::Dxf(e) => write!(f, "{e}"),
            ErroDoCarimbo::ArquivoGrande { bytes, maximo } => write!(
                f,
                "O arquivo tem {} MiB e o limite do carimbo é {} MiB.",
                bytes / (1024 * 1024),
                maximo / (1024 * 1024)
            ),
            ErroDoCarimbo::EntidadesDemais { total, maximo } => write!(
                f,
                "O arquivo tem {total} entidades e o limite do carimbo é {maximo}."
            ),
            ErroDoCarimbo::SemCarimbo(motivo) => {
                write!(
                    f,
                    "O arquivo não tem um carimbo que se possa importar: {motivo}"
                )
            }
            ErroDoCarimbo::DestinosNaoConferem {
                esperados,
                recebidos,
            } => write!(
                f,
                "O carimbo tem {esperados} campos e vieram {recebidos} destinos."
            ),
        }
    }
}

impl std::error::Error for ErroDoCarimbo {}

impl From<ErroDxf> for ErroDoCarimbo {
    fn from(e: ErroDxf) -> Self {
        ErroDoCarimbo::Dxf(e)
    }
}

/// De onde o candidato saiu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigemDoCandidato {
    /// Um bloco nomeado do arquivo.
    Bloco,
    /// O espaço do modelo (arquivo salvo por WBLOCK).
    EspacoDoModelo,
}

/// Para onde vai o valor de um atributo do carimbo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinoDoCampo {
    /// O valor sai do projeto ([`CampoAutomatico`]).
    Automatico(CampoAutomatico),
    /// O usuário preenche, no painel do carimbo, como campo livre.
    AMao,
}

/// Uma definição de atributo (ATTDEF) do carimbo e o casamento sugerido.
#[derive(Clone, Debug, PartialEq)]
pub struct CampoImportado {
    /// A etiqueta como veio no arquivo.
    pub etiqueta: String,
    /// O valor padrão do ATTDEF.
    pub valor_padrao: String,
    pub sugestao: DestinoDoCampo,
    /// O casamento veio da lista de apelidos (e não da etiqueta do campo).
    pub por_apelido: bool,
    /// A etiqueta está vazia.
    pub vazia: bool,
    /// Outra definição do bloco tem a mesma etiqueta (sem olhar a caixa).
    pub repetida: bool,
}

/// O carimbo pronto para entrar num desenho: o bloco, o que ele usa e as tabelas, **em mm**.
#[derive(Clone, Debug, PartialEq)]
pub struct PacoteDoCarimbo {
    /// O bloco do carimbo (nome limpo).
    pub bloco: Bloco,
    /// Os blocos aninhados, **dependências primeiro** (cada bloco vem depois dos que ele insere).
    pub dependencias: Vec<Bloco>,
    pub camadas: Vec<Camada>,
    pub tipos_linha: Vec<TipoLinha>,
    pub estilos_texto: Vec<EstiloTexto>,
}

/// Um carimbo que o arquivo oferece.
#[derive(Clone, Debug, PartialEq)]
pub struct CandidatoDeCarimbo {
    /// O nome mostrado e o do bloco (limpo, sem os caracteres que o AutoCAD recusa).
    pub nome: String,
    pub origem: OrigemDoCandidato,
    pub pacote: PacoteDoCarimbo,
    /// Um por ATTDEF do bloco, na ordem dele.
    pub campos: Vec<CampoImportado>,
    /// O tamanho do carimbo, em mm.
    pub largura_mm: f64,
    pub altura_mm: f64,
    /// Os avisos deste candidato (sem campos, unidade, o que ficou de fora...).
    pub avisos: Vec<String>,
}

impl CandidatoDeCarimbo {
    /// Os destinos sugeridos, um por campo (a base para a tela e para [`PacoteDoCarimbo::com_destinos`]).
    pub fn destinos_sugeridos(&self) -> Vec<DestinoDoCampo> {
        self.campos.iter().map(|c| c.sugestao).collect()
    }
}

/// O que a importação achou no arquivo.
#[derive(Clone, Debug, PartialEq)]
pub struct CarimboImportado {
    /// Os carimbos oferecidos (nunca vazio). Com o espaço do modelo e blocos, o do modelo vem
    /// primeiro.
    pub candidatos: Vec<CandidatoDeCarimbo>,
    /// Avisos do arquivo inteiro (do leitor, de blocos que não foram oferecidos).
    pub avisos: Vec<String>,
}

// ---------------------------------------------------------------------------------------
// Casamento das etiquetas
// ---------------------------------------------------------------------------------------

fn sem_acento(c: char) -> char {
    match c {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
        'Ç' => 'C',
        'È' | 'É' | 'Ê' | 'Ë' => 'E',
        'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
        'Ñ' => 'N',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
        'Ý' => 'Y',
        outro => outro,
    }
}

/// A chave do casamento: maiúsculas, sem acento, só letras e números ASCII.
pub fn chave_da_etiqueta(etiqueta: &str) -> String {
    etiqueta
        .chars()
        .flat_map(char::to_uppercase)
        .map(sem_acento)
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// O campo automático que a etiqueta sugere e se foi por apelido. `None`: campo à mão.
pub fn casar_etiqueta(etiqueta: &str) -> Option<(CampoAutomatico, bool)> {
    let chave = chave_da_etiqueta(etiqueta);
    if chave.is_empty() {
        return None;
    }
    if let Some(c) = CampoAutomatico::TODOS
        .into_iter()
        .find(|c| chave_da_etiqueta(c.etiqueta()) == chave)
    {
        return Some((c, false));
    }
    APELIDOS_DAS_ETIQUETAS
        .iter()
        .find(|(a, _)| *a == chave)
        .map(|&(_, c)| (c, true))
}

// ---------------------------------------------------------------------------------------
// Nomes
// ---------------------------------------------------------------------------------------

/// O nome sem o que o AutoCAD recusa em nome de bloco (`<>/\":;?*|=,` e a crase), sem controle,
/// sem `*` na frente (bloco anônimo) e com no máximo 100 caracteres.
pub fn limpar_nome_de_bloco(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| {
            if c.is_control() || "<>/\\\":;?*|=,`".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(100)
        .collect();
    let limpo = limpo.trim().to_owned();
    if limpo.is_empty() {
        "CARIMBO".to_owned()
    } else {
        limpo
    }
}

/// Com que nome entra o bloco do escritório que se chamava como o carimbo padrão.
const NOME_SUBSTITUTO_DO_RESERVADO: &str = "AX-CARIMBO-PADRAO-EMPRESA";

/// O nome é o do bloco do carimbo padrão (sem diferença de caixa)?
fn nome_reservado(nome: &str) -> bool {
    nome.eq_ignore_ascii_case(NOME_DO_BLOCO_PADRAO)
}

/// O nome do bloco a partir do nome do arquivo: sem pasta nem extensão.
fn nome_do_arquivo_para_bloco(arquivo: Option<&str>) -> String {
    let Some(a) = arquivo else {
        return "CARIMBO-IMPORTADO".to_owned();
    };
    let ultimo = a.rsplit(['/', '\\']).next().unwrap_or(a);
    let sem_extensao = match ultimo.rsplit_once('.') {
        Some((base, ext)) if !base.is_empty() && ext.len() <= 4 => base,
        _ => ultimo,
    };
    limpar_nome_de_bloco(sem_extensao)
}

/// `nome`, ou `nome_2`, `nome_3`... se já está em `usados` (sem diferença de caixa).
fn nome_unico(nome: &str, usados: &HashSet<String>) -> String {
    let livre = |n: &str| !usados.contains(&n.to_lowercase());
    if livre(nome) {
        return nome.to_owned();
    }
    (2..)
        .map(|k| {
            let sufixo = format!("_{k}");
            let base: String = nome.chars().take(100).collect();
            format!("{base}{sufixo}")
        })
        .find(|n| livre(n))
        .expect("sempre há um nome livre")
}

// ---------------------------------------------------------------------------------------
// O cabeçalho (unidade e ponto de inserção)
// ---------------------------------------------------------------------------------------

/// O que o cabeçalho do DXF diz e o leitor não guarda (o documento lido não diferencia "sem
/// `$INSUNITS`" de milímetros e não guarda o `$INSBASE`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Cabecalho {
    unidade: Option<i32>,
    insbase: Option<(f64, f64)>,
}

/// O inteiro do cabeçalho como o leitor de DXF o aceita: `4`, ou o inteiro escrito como real
/// (`4.0`, `4e0`), arredondado ao mais próximo.
fn inteiro_ou_real(v: &str) -> Option<i32> {
    let v = v.trim();
    v.parse::<i32>().ok().or_else(|| {
        let d: f64 = v.parse().ok()?;
        (d.is_finite() && d.abs() <= f64::from(i32::MAX)).then(|| d.round_ties_even() as i32)
    })
}

fn ler_cabecalho(dados: &[u8]) -> Cabecalho {
    let dados = dados.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(dados);
    let mut linhas = dados
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let texto = |l: &[u8]| String::from_utf8_lossy(l).trim().to_owned();
    let mut c = Cabecalho::default();
    let mut na_secao = false;
    let mut variavel = String::new();
    let (mut bx, mut by) = (None, None);
    while let (Some(cod), Some(val)) = (linhas.next(), linhas.next()) {
        let (cod, val) = (texto(cod), texto(val));
        match (cod.as_str(), val.as_str()) {
            ("0", "ENDSEC") if na_secao => break,
            ("0", "EOF") => break,
            ("0", "SECTION") => {}
            ("2", "HEADER") => na_secao = true,
            ("2", _) if !na_secao => {}
            _ if !na_secao => {}
            ("9", v) => variavel = v.to_owned(),
            ("70", v) if variavel == "$INSUNITS" => c.unidade = inteiro_ou_real(v),
            ("10", v) if variavel == "$INSBASE" => bx = v.parse::<f64>().ok(),
            ("20", v) if variavel == "$INSBASE" => by = v.parse::<f64>().ok(),
            _ => {}
        }
    }
    if let (Some(x), Some(y)) = (bx, by)
        && x.is_finite()
        && y.is_finite()
    {
        c.insbase = Some((x, y));
    }
    c
}

/// Milímetros por unidade do `$INSUNITS`. `None`: unidade que não faz sentido num carimbo (ou sem
/// unidade).
fn mm_por_unidade(unidade: i32) -> Option<f64> {
    match unidade {
        1 => Some(25.4),
        2 => Some(304.8),
        4 => Some(1.0),
        5 => Some(10.0),
        6 => Some(1000.0),
        10 => Some(914.4),
        14 => Some(100.0),
        _ => None,
    }
}

fn nome_da_unidade(unidade: i32) -> &'static str {
    match unidade {
        1 => "polegadas",
        2 => "pés",
        4 => "milímetros",
        5 => "centímetros",
        6 => "metros",
        10 => "jardas",
        14 => "decímetros",
        _ => "?",
    }
}

// ---------------------------------------------------------------------------------------
// A importação
// ---------------------------------------------------------------------------------------

/// Lê o DXF e devolve os carimbos que ele oferece (ver o módulo).
///
/// # Erros
///
/// [`ErroDoCarimbo`]: arquivo grande demais ou com entidades demais, DXF que o leitor recusa
/// (binário, vazio, truncado) e arquivo sem nenhum carimbo aproveitável.
pub fn importar_carimbo_dxf(
    bytes: &[u8],
    opcoes: &OpcoesDaImportacao,
) -> Result<CarimboImportado, ErroDoCarimbo> {
    if bytes.len() > opcoes.max_bytes {
        return Err(ErroDoCarimbo::ArquivoGrande {
            bytes: bytes.len(),
            maximo: opcoes.max_bytes,
        });
    }
    let leitura = ler_dxf_com(bytes, &OpcoesLeitura { recuperar: true })?;
    let doc = leitura.documento;
    let total: usize = doc.listas().map(<[Entidade2D]>::len).sum();
    if total > opcoes.max_entidades {
        return Err(ErroDoCarimbo::EntidadesDemais {
            total,
            maximo: opcoes.max_entidades,
        });
    }
    let mut avisos: Vec<String> = leitura
        .avisos
        .iter()
        .take(MAX_AVISOS_DO_LEITOR)
        .map(|a| format!("Leitura do DXF: {a}"))
        .collect();
    if leitura.avisos.len() > MAX_AVISOS_DO_LEITOR {
        avisos.push(format!(
            "Leitura do DXF: e mais {} avisos.",
            leitura.avisos.len() - MAX_AVISOS_DO_LEITOR
        ));
    }

    let cabecalho = ler_cabecalho(bytes);
    let mut avisos_da_unidade = Vec::new();
    let fator = match cabecalho.unidade {
        Some(u) if mm_por_unidade(u).is_some() => {
            let f = mm_por_unidade(u).unwrap_or(1.0);
            if (f - 1.0).abs() > 1e-12 {
                avisos_da_unidade.push(format!(
                    "O arquivo está em {}: o carimbo foi convertido para milímetros (x {f}).",
                    nome_da_unidade(u)
                ));
            }
            f
        }
        Some(0) | None => {
            avisos_da_unidade.push(
                "O arquivo não diz a unidade ($INSUNITS): tratei como milímetros. Confira o \
                 tamanho do carimbo."
                    .to_owned(),
            );
            1.0
        }
        Some(u) => {
            avisos_da_unidade.push(format!(
                "A unidade do arquivo ($INSUNITS = {u}) não faz sentido para um carimbo: tratei \
                 como milímetros. Confira o tamanho do carimbo."
            ));
            1.0
        }
    };

    let mut candidatos: Vec<CandidatoDeCarimbo> = Vec::new();
    let mut recusados: Vec<String> = Vec::new();
    let indice = indice_de_blocos(&doc);
    let nomeado = |b: &Bloco| {
        !b.anonimo && !b.nome.starts_with('*') && !b.nome.is_empty() && !b.entidades.is_empty()
    };
    let modelo_com_desenho = doc
        .modelo
        .iter()
        .any(|e| !matches!(e.forma, Forma2D::Janela(_)));
    let modelo_tem_atributos = doc
        .modelo
        .iter()
        .any(|e| matches!(e.forma, Forma2D::DefinicaoAtributo(_)));
    let blocos_com_atributos: Vec<usize> = doc
        .blocos
        .iter()
        .enumerate()
        .filter(|(_, b)| nomeado(b) && b.tem_atributos())
        .map(|(i, _)| i)
        .collect();
    let mut raizes: Vec<Raiz> = Vec::new();
    if modelo_tem_atributos {
        raizes.push(Raiz::Modelo);
    }
    // Até o teto, a ordem é a do arquivo; acima dele, o que fica na lista é escolhido (ver
    // `escolher_os_mais_provaveis`) e não o que veio primeiro.
    if blocos_com_atributos.len() > MAX_CANDIDATOS {
        raizes.extend(escolher_os_mais_provaveis(&doc, &blocos_com_atributos));
    } else {
        raizes.extend(blocos_com_atributos.iter().map(|&i| Raiz::Bloco(i)));
    }
    if raizes.is_empty() {
        if modelo_com_desenho {
            raizes.push(Raiz::Modelo);
        }
        raizes.extend(
            doc.blocos
                .iter()
                .enumerate()
                .filter(|(_, b)| nomeado(b))
                .map(|(i, _)| Raiz::Bloco(i)),
        );
    }
    if let Some(nome) = &opcoes.so_o_bloco {
        raizes.retain(|r| match r {
            Raiz::Bloco(i) => limpar_nome_de_bloco(&doc.blocos[*i].nome).eq_ignore_ascii_case(nome),
            Raiz::Modelo => false,
        });
    } else if raizes.len() > MAX_CANDIDATOS {
        avisos.push(format!(
            "O arquivo oferece {} carimbos; só os {MAX_CANDIDATOS} primeiros foram listados.",
            raizes.len()
        ));
        raizes.truncate(MAX_CANDIDATOS);
    }
    let nome_do_modelo = nome_do_arquivo_para_bloco(opcoes.nome_do_arquivo.as_deref());
    for raiz in raizes {
        let rotulo = match raiz {
            Raiz::Modelo => format!("o desenho do arquivo ({nome_do_modelo})"),
            Raiz::Bloco(i) => format!("o bloco «{}»", doc.blocos[i].nome),
        };
        match montar_candidato(
            &doc,
            &indice,
            raiz,
            &nome_do_modelo,
            fator,
            cabecalho.insbase,
            opcoes,
        ) {
            Ok(mut c) => {
                let mut todos = avisos_da_unidade.clone();
                todos.append(&mut c.avisos);
                c.avisos = todos;
                candidatos.push(c);
            }
            Err(motivo) => recusados.push(format!("Não ofereci {rotulo}: {motivo}")),
        }
    }
    avisos.extend(recusados.iter().cloned());
    if candidatos.is_empty() {
        let motivo = recusados.into_iter().next().unwrap_or_else(|| {
            "não há bloco com desenho nem entidades no espaço do modelo.".to_owned()
        });
        return Err(ErroDoCarimbo::SemCarimbo(motivo));
    }
    Ok(CarimboImportado { candidatos, avisos })
}

/// Os blocos candidatos em ordem de "provável carimbo", para o teto de [`MAX_CANDIDATOS`] cortar o
/// que menos se parece com um: primeiro os que **nenhum outro candidato insere** (as raízes de
/// verdade; as células de um carimbo grande não empurram o carimbo para fora da lista), depois os
/// de **mais definições de atributo** (o carimbo tem muitos campos; a etiqueta de sala, um ou dois)
/// e, por fim, a ordem do arquivo.
fn escolher_os_mais_provaveis(doc: &Documento2D, candidatos: &[usize]) -> Vec<Raiz> {
    let eh_candidato: HashSet<usize> = candidatos.iter().copied().collect();
    let indice = indice_de_blocos(doc);
    let mut inserido: HashSet<usize> = HashSet::new();
    for &dono in candidatos {
        for e in &doc.blocos[dono].entidades {
            if let Forma2D::Insercao(i) = &e.forma
                && let Some(&c) = indice.get(&i.nome_bloco.to_lowercase())
                && c != dono
                && eh_candidato.contains(&c)
            {
                inserido.insert(c);
            }
        }
    }
    let n_atributos = |i: usize| {
        doc.blocos[i]
            .entidades
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::DefinicaoAtributo(_)))
            .count()
    };
    let mut ordem: Vec<usize> = candidatos.to_vec();
    // `sort_by_key` é estável: a ordem do arquivo desempata.
    ordem.sort_by_key(|&i| (inserido.contains(&i), std::cmp::Reverse(n_atributos(i))));
    ordem.into_iter().map(Raiz::Bloco).collect()
}

#[derive(Clone, Copy)]
enum Raiz {
    Modelo,
    Bloco(usize),
}

fn indice_de_blocos(doc: &Documento2D) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for (i, b) in doc.blocos.iter().enumerate() {
        m.entry(b.nome.to_lowercase()).or_insert(i);
    }
    m
}

// ---------------------------------------------------------------------------------------
// Um candidato
// ---------------------------------------------------------------------------------------

/// A posição de uma entidade numa lista: `(lista, posição)`; a lista é o índice do bloco ou
/// `usize::MAX` para o espaço do modelo.
type Posicao = (usize, usize);
const LISTA_DO_MODELO: usize = usize::MAX;

/// O alcance de um candidato: os blocos que ele usa (dependências primeiro) e as inserções cortadas.
struct Alcance<'a> {
    doc: &'a Documento2D,
    indice: &'a HashMap<String, usize>,
    max_profundidade: usize,
    /// 0 não visitado, 1 na pilha, 2 pronto.
    estado: Vec<u8>,
    ordem: Vec<usize>,
    cortadas: HashSet<Posicao>,
    avisos: Vec<String>,
}

impl Alcance<'_> {
    fn lista(&self, l: usize) -> &[Entidade2D] {
        if l == LISTA_DO_MODELO {
            &self.doc.modelo
        } else {
            &self.doc.blocos[l].entidades
        }
    }

    fn visitar(&mut self, l: usize, profundidade: usize) {
        if l != LISTA_DO_MODELO {
            self.estado[l] = 1;
        }
        // Só `nome_bloco`, para não segurar o empréstimo da lista.
        let insercoes: Vec<(usize, String)> = self
            .lista(l)
            .iter()
            .enumerate()
            .filter_map(|(p, e)| match &e.forma {
                Forma2D::Insercao(i) => Some((p, i.nome_bloco.clone())),
                _ => None,
            })
            .collect();
        for (p, nome) in insercoes {
            let Some(&c) = self.indice.get(&nome.to_lowercase()) else {
                self.cortadas.insert((l, p));
                self.avisos.push(format!(
                    "O carimbo insere o bloco «{nome}», que não existe no arquivo: a inserção \
                     foi tirada."
                ));
                continue;
            };
            if self.estado[c] == 1 {
                self.cortadas.insert((l, p));
                self.avisos.push(format!(
                    "O bloco «{nome}» se insere a si mesmo (direta ou indiretamente): a inserção \
                     que fecha o ciclo foi tirada."
                ));
            } else if profundidade + 1 > self.max_profundidade {
                self.cortadas.insert((l, p));
                self.avisos.push(format!(
                    "Blocos aninhados além de {} níveis: a inserção de «{nome}» foi tirada.",
                    self.max_profundidade
                ));
            } else if self.estado[c] == 0 {
                self.visitar(c, profundidade + 1);
            }
        }
        if l != LISTA_DO_MODELO {
            self.estado[l] = 2;
            self.ordem.push(l);
        }
    }
}

fn montar_candidato(
    doc: &Documento2D,
    indice: &HashMap<String, usize>,
    raiz: Raiz,
    nome_do_modelo: &str,
    fator: f64,
    insbase: Option<(f64, f64)>,
    opcoes: &OpcoesDaImportacao,
) -> Result<CandidatoDeCarimbo, String> {
    let (lista_da_raiz, origem) = match raiz {
        Raiz::Modelo => (LISTA_DO_MODELO, OrigemDoCandidato::EspacoDoModelo),
        Raiz::Bloco(i) => (i, OrigemDoCandidato::Bloco),
    };
    let mut alcance = Alcance {
        doc,
        indice,
        max_profundidade: opcoes.max_profundidade.min(64),
        estado: vec![0; doc.blocos.len()],
        ordem: Vec::new(),
        cortadas: HashSet::new(),
        avisos: Vec::new(),
    };
    alcance.visitar(lista_da_raiz, 0);
    let mut avisos = std::mem::take(&mut alcance.avisos);
    // Dependências primeiro; a raiz (se é bloco) é o último da ordem e sai dela.
    let dependencias_idx: Vec<usize> = alcance
        .ordem
        .iter()
        .copied()
        .filter(|&b| b != lista_da_raiz)
        .collect();

    // Os nomes limpos e únicos.
    let nome_da_raiz = match raiz {
        Raiz::Modelo => nome_do_modelo.to_owned(),
        Raiz::Bloco(i) => limpar_nome_de_bloco(&doc.blocos[i].nome),
    };
    // O nome do carimbo padrão do programa é reservado: um bloco do escritório com esse nome (o
    // escritório editou o exportado) entra com outro, para "voltar ao padrão" não pegar o dele.
    let mut nome_da_raiz = nome_da_raiz;
    if nome_reservado(&nome_da_raiz) {
        avisos.push(format!(
            "O nome «{nome_da_raiz}» é reservado ao carimbo padrão do programa: o carimbo entrou              como «{NOME_SUBSTITUTO_DO_RESERVADO}»."
        ));
        nome_da_raiz = NOME_SUBSTITUTO_DO_RESERVADO.to_owned();
    }
    let mut usados: HashSet<String> = HashSet::new();
    usados.insert(nome_da_raiz.to_lowercase());
    usados.insert(NOME_DO_BLOCO_PADRAO.to_lowercase());
    let mut novo_nome: HashMap<usize, String> = HashMap::new();
    for &d in &dependencias_idx {
        let limpo = limpar_nome_de_bloco(&doc.blocos[d].nome);
        let n = nome_unico(&limpo, &usados);
        if nome_reservado(&limpo) {
            avisos.push(format!(
                "O nome «{limpo}» é reservado ao carimbo padrão do programa: o bloco aninhado                  entrou como «{n}»."
            ));
        }
        usados.insert(n.to_lowercase());
        novo_nome.insert(d, n);
    }

    let mut descartadas = Descartadas::default();
    let copiar = |l: usize, descartadas: &mut Descartadas| -> Vec<Entidade2D> {
        let mut saida = Vec::new();
        for (p, e) in alcance.lista(l).iter().enumerate() {
            if alcance.cortadas.contains(&(l, p)) {
                continue;
            }
            let mut e = e.clone();
            if let Forma2D::Insercao(i) = &mut e.forma
                && let Some(&c) = indice.get(&i.nome_bloco.to_lowercase())
            {
                i.nome_bloco = if c == lista_da_raiz {
                    nome_da_raiz.clone()
                } else {
                    novo_nome
                        .get(&c)
                        .cloned()
                        .unwrap_or_else(|| i.nome_bloco.clone())
                };
            }
            if let Some(e) = escalar_entidade(e, fator, descartadas) {
                saida.push(e);
            }
        }
        saida
    };

    let mut dependencias: Vec<Bloco> = Vec::new();
    for &d in &dependencias_idx {
        let origem_b = &doc.blocos[d];
        let mut b = Bloco::novo(novo_nome[&d].clone());
        b.descricao = origem_b.descricao.clone();
        b.ponto_base = escalar_ponto(origem_b.ponto_base, fator);
        b.entidades = copiar(d, &mut descartadas);
        dependencias.push(b);
    }
    let mut bloco = Bloco::novo(nome_da_raiz.clone());
    bloco.entidades = copiar(lista_da_raiz, &mut descartadas);
    match raiz {
        Raiz::Modelo => {
            let (x, y) = insbase.unwrap_or((0.0, 0.0));
            bloco.ponto_base = escalar_ponto(Vetor3D::novo(x, y, 0.0), fator);
        }
        Raiz::Bloco(i) => {
            bloco.descricao = doc.blocos[i].descricao.clone();
            bloco.ponto_base = escalar_ponto(doc.blocos[i].ponto_base, fator);
        }
    }
    avisos.extend(descartadas.avisos());

    if bloco.entidades.is_empty() {
        return Err("o desenho não tem nada que se possa importar.".to_owned());
    }
    let total: usize = bloco.entidades.len()
        + dependencias
            .iter()
            .map(|b| b.entidades.len())
            .sum::<usize>();
    if total > MAX_ENTIDADES_DO_CARIMBO {
        return Err(format!(
            "tem {total} entidades (com os blocos que usa) e o limite é {MAX_ENTIDADES_DO_CARIMBO}."
        ));
    }
    let n_atributos = bloco
        .entidades
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::DefinicaoAtributo(_)))
        .count();
    if n_atributos > MAX_ATRIBUTOS_DO_CARIMBO {
        return Err(format!(
            "tem {n_atributos} definições de atributo e o limite é {MAX_ATRIBUTOS_DO_CARIMBO}."
        ));
    }
    if expandidas(&bloco, &dependencias) > opcoes.max_expandidas {
        return Err(format!(
            "os blocos aninhados se repetem a ponto de passar de {} entidades desenhadas.",
            opcoes.max_expandidas
        ));
    }

    // As tabelas de que as entidades dependem.
    let (camadas, tipos_linha, estilos_texto) = tabelas_usadas(doc, &bloco, &dependencias, fator);

    let pacote = PacoteDoCarimbo {
        bloco,
        dependencias,
        camadas,
        tipos_linha,
        estilos_texto,
    };
    // Números finitos e medida.
    let medida = pacote.em_documento();
    if let Some(onde) = medida.primeiro_numero_invalido() {
        return Err(format!(
            "tem um número que não é finito depois da conversão de unidade ({onde})."
        ));
    }
    let mut sonda = medida.clone();
    sonda
        .modelo
        .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: pacote.bloco.nome.clone(),
            ..Insercao::default()
        })));
    let (largura, altura) = match crate::documento::limites(&sonda) {
        Some(c) => (c.max.x - c.min.x, c.max.y - c.min.y),
        None => {
            avisos.push(
                "O carimbo não tem nada visível além dos campos: ficará vazio na prancha."
                    .to_owned(),
            );
            (0.0, 0.0)
        }
    };
    if !largura.is_finite()
        || !altura.is_finite()
        || largura > MAX_MEDIDA_DO_CARIMBO_MM
        || altura > MAX_MEDIDA_DO_CARIMBO_MM
    {
        return Err(format!(
            "a medida ({largura:.0} x {altura:.0} mm) não é de um carimbo; confira a unidade do arquivo."
        ));
    }
    if largura > LADO_MAIOR_DO_A0_MM || altura > LADO_MAIOR_DO_A0_MM {
        avisos.push(format!(
            "O carimbo mede {largura:.0} x {altura:.0} mm: não cabe nem numa folha A0. Confira a \
             unidade do arquivo."
        ));
    }

    // Os campos.
    let mut campos: Vec<CampoImportado> = Vec::new();
    for e in &pacote.bloco.entidades {
        let Forma2D::DefinicaoAtributo(d) = &e.forma else {
            continue;
        };
        let vazia = chave_da_etiqueta(&d.etiqueta).is_empty();
        let (sugestao, por_apelido) = match casar_etiqueta(&d.etiqueta) {
            Some((c, a)) => (DestinoDoCampo::Automatico(c), a),
            None => (DestinoDoCampo::AMao, false),
        };
        campos.push(CampoImportado {
            etiqueta: d.etiqueta.clone(),
            valor_padrao: d.texto.valor.clone(),
            sugestao,
            por_apelido,
            vazia,
            repetida: false,
        });
    }
    let mut contagem: HashMap<String, usize> = HashMap::new();
    for c in &campos {
        *contagem
            .entry(c.etiqueta.trim().to_uppercase())
            .or_default() += 1;
    }
    for c in &mut campos {
        c.repetida = !c.vazia && contagem[&c.etiqueta.trim().to_uppercase()] > 1;
    }
    if campos.is_empty() {
        avisos
            .push("Carimbo sem campos: não há definição de atributo (ATTDEF) no bloco.".to_owned());
    }
    if campos.iter().any(|c| c.vazia) {
        avisos.push(
            "Há atributo com etiqueta vazia: ele fica como campo à mão, com o nome CAMPO_n."
                .to_owned(),
        );
    }
    let repetidas: Vec<&str> = campos
        .iter()
        .filter(|c| c.repetida)
        .map(|c| c.etiqueta.as_str())
        .collect::<Vec<_>>();
    if !repetidas.is_empty() {
        let mut unicas: Vec<&str> = Vec::new();
        for r in repetidas {
            if !unicas.iter().any(|u| u.eq_ignore_ascii_case(r)) {
                unicas.push(r);
            }
        }
        avisos.push(format!(
            "Etiquetas repetidas no carimbo ({}): todas recebem o mesmo valor.",
            unicas.join(", ")
        ));
    }

    Ok(CandidatoDeCarimbo {
        nome: nome_da_raiz,
        origem,
        pacote,
        campos,
        largura_mm: largura,
        altura_mm: altura,
        avisos,
    })
}

/// O que ficou de fora do bloco, por tipo.
#[derive(Default)]
struct Descartadas {
    cotas: usize,
    janelas: usize,
    guardadas: usize,
}

impl Descartadas {
    fn avisos(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.cotas > 0 {
            v.push(format!(
                "{} cota(s) dentro do carimbo não foram importadas.",
                self.cotas
            ));
        }
        if self.janelas > 0 {
            v.push(format!(
                "{} janela(s) dentro do carimbo não foram importadas.",
                self.janelas
            ));
        }
        if self.guardadas > 0 {
            v.push(format!(
                "{} entidade(s) de tipo que o programa não interpreta (elipse, spline...) não \
                 foram importadas porque o arquivo não está em milímetros e não há como mudá-las \
                 de escala.",
                self.guardadas
            ));
        }
        v
    }
}

fn escalar_ponto(p: Vetor3D, k: f64) -> Vetor3D {
    Vetor3D::novo(p.x * k, p.y * k, p.z)
}

/// A entidade escalada por `k` em torno da origem (a conversão de unidade). `None`: a entidade
/// não entra no carimbo.
fn escalar_entidade(
    mut e: Entidade2D,
    k: f64,
    descartadas: &mut Descartadas,
) -> Option<Entidade2D> {
    match &mut e.forma {
        Forma2D::Cota(_) => {
            descartadas.cotas += 1;
            return None;
        }
        Forma2D::Janela(_) => {
            descartadas.janelas += 1;
            return None;
        }
        Forma2D::Guardada { .. } => {
            if (k - 1.0).abs() > 1e-12 {
                descartadas.guardadas += 1;
                return None;
            }
            return Some(e);
        }
        _ => {}
    }
    if (k - 1.0).abs() <= 1e-12 {
        return Some(e);
    }
    match &mut e.forma {
        Forma2D::DefinicaoAtributo(d) => {
            d.texto.posicao = escalar_ponto(d.texto.posicao, k);
            d.texto.ponto_alinhamento = escalar_ponto(d.texto.ponto_alinhamento, k);
            d.texto.altura *= k;
        }
        Forma2D::Insercao(i) => {
            // A escala da inserção não muda: o bloco que ela insere também foi escalado.
            let escala = i.escala;
            let s = Similaridade::escalar(Ponto2D::novo(0.0, 0.0), k);
            if let Some(Forma2D::Insercao(mut nova)) =
                transformar_forma(&Forma2D::Insercao(i.clone()), &s)
            {
                nova.escala = escala;
                *i = nova;
            }
        }
        forma => {
            let s = Similaridade::escalar(Ponto2D::novo(0.0, 0.0), k);
            if let Some(nova) = transformar_forma(forma, &s) {
                *forma = nova;
            }
        }
    }
    Some(e)
}

/// Quantas entidades o carimbo desenha, contando cada inserção pelo que o bloco dela repete
/// (satura em vez de estourar).
fn expandidas(bloco: &Bloco, dependencias: &[Bloco]) -> usize {
    let mut por_nome: HashMap<String, usize> = HashMap::new();
    let conta = |b: &Bloco, por_nome: &HashMap<String, usize>| -> usize {
        b.entidades.iter().fold(0usize, |acc, e| {
            let parcela = match &e.forma {
                Forma2D::Insercao(i) => 1usize.saturating_add(
                    por_nome
                        .get(&i.nome_bloco.to_lowercase())
                        .copied()
                        .unwrap_or(0),
                ),
                _ => 1,
            };
            acc.saturating_add(parcela)
        })
    };
    // Dependências primeiro: cada uma só depende das anteriores.
    for d in dependencias {
        let n = conta(d, &por_nome);
        por_nome.insert(d.nome.to_lowercase(), n);
    }
    conta(bloco, &por_nome)
}

fn nome_de_tipo_do_sistema(nome: &str) -> bool {
    nome.is_empty()
        || ["continuous", "bylayer", "byblock"]
            .iter()
            .any(|s| nome.eq_ignore_ascii_case(s))
}

/// As camadas, os tipos de linha e os estilos de texto de que o carimbo precisa, vindos do
/// arquivo (a camada `0` e o estilo `Standard` já existem em todo desenho e não vão).
fn tabelas_usadas(
    doc: &Documento2D,
    bloco: &Bloco,
    dependencias: &[Bloco],
    fator: f64,
) -> (Vec<Camada>, Vec<TipoLinha>, Vec<EstiloTexto>) {
    let mut camadas: Vec<String> = Vec::new();
    let mut tipos: Vec<String> = Vec::new();
    let mut estilos: Vec<String> = Vec::new();
    let mut ver_texto = |estilo: &str| {
        if !estilo.eq_ignore_ascii_case("Standard") && !estilo.is_empty() {
            estilos.push(estilo.to_owned());
        }
    };
    let blocos = std::iter::once(bloco).chain(dependencias);
    for b in blocos {
        for e in &b.entidades {
            camadas.push(e.comuns.camada.clone());
            tipos.push(e.comuns.tipo_linha.clone());
            match &e.forma {
                Forma2D::Texto(t) => ver_texto(&t.estilo),
                Forma2D::DefinicaoAtributo(d) => ver_texto(&d.texto.estilo),
                Forma2D::TextoMultilinha(t) => ver_texto(&t.estilo),
                Forma2D::Insercao(i) => {
                    for a in &i.atributos {
                        ver_texto(&a.texto.estilo);
                        camadas.push(a.comuns.camada.clone());
                    }
                }
                _ => {}
            }
        }
    }
    let mut camadas_saida: Vec<Camada> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    for nome in camadas {
        if nome == "0" || !vistos.insert(nome.to_lowercase()) {
            continue;
        }
        if let Some(c) = doc.camada(&nome) {
            tipos.push(c.tipo_linha.clone());
            camadas_saida.push(c.clone());
        }
    }
    let mut tipos_saida: Vec<TipoLinha> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    for nome in tipos {
        if nome_de_tipo_do_sistema(&nome) || !vistos.insert(nome.to_lowercase()) {
            continue;
        }
        if let Some(t) = doc.tipo_linha(&nome) {
            let mut t = t.clone();
            for x in &mut t.elementos {
                *x *= fator;
            }
            tipos_saida.push(t);
        }
    }
    let mut estilos_saida: Vec<EstiloTexto> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    for nome in estilos {
        if !vistos.insert(nome.to_lowercase()) {
            continue;
        }
        if let Some(s) = doc.estilo_texto(&nome) {
            let mut s = s.clone();
            s.altura *= fator;
            s.ultima_altura *= fator;
            estilos_saida.push(s);
        }
    }
    (camadas_saida, tipos_saida, estilos_saida)
}

// ---------------------------------------------------------------------------------------
// O pacote
// ---------------------------------------------------------------------------------------

impl PacoteDoCarimbo {
    /// O nome do bloco do carimbo.
    pub fn nome(&self) -> &str {
        &self.bloco.nome
    }

    /// As etiquetas das definições de atributo do bloco, na ordem dele.
    pub fn etiquetas(&self) -> Vec<String> {
        self.bloco
            .entidades
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::DefinicaoAtributo(d) => Some(d.etiqueta.clone()),
                _ => None,
            })
            .collect()
    }

    /// O pacote num documento: os blocos e as tabelas (para gravar o carimbo da empresa num DXF
    /// com o gravador do programa e para medir).
    pub fn em_documento(&self) -> Documento2D {
        let mut d = Documento2D::novo();
        for c in &self.camadas {
            if d.camada(&c.nome).is_none() {
                d.camadas.push(c.clone());
            }
        }
        for t in &self.tipos_linha {
            if d.tipo_linha(&t.nome).is_none() {
                d.tipos_linha.push(t.clone());
            }
        }
        for s in &self.estilos_texto {
            if d.estilo_texto(&s.nome).is_none() {
                d.estilos_texto.push(s.clone());
            }
        }
        d.blocos = self.dependencias.clone();
        d.blocos.push(self.bloco.clone());
        d
    }

    /// O pacote com as etiquetas dos ATTDEFs **reescritas** conforme `destinos` (um por definição,
    /// na ordem do bloco): a do campo automático escolhido, ou a original para o campo à mão
    /// (vazia vira `CAMPO_n`, e a que coincidiria com a de um campo automático ganha `_A_MAO`).
    ///
    /// # Erros
    ///
    /// [`ErroDoCarimbo::DestinosNaoConferem`] se `destinos` não tem um item por definição.
    pub fn com_destinos(
        &self,
        destinos: &[DestinoDoCampo],
    ) -> Result<PacoteDoCarimbo, ErroDoCarimbo> {
        let esperados = self.etiquetas().len();
        if destinos.len() != esperados {
            return Err(ErroDoCarimbo::DestinosNaoConferem {
                esperados,
                recebidos: destinos.len(),
            });
        }
        let mut novo = self.clone();
        let mut k = 0usize;
        for e in &mut novo.bloco.entidades {
            let Forma2D::DefinicaoAtributo(d) = &mut e.forma else {
                continue;
            };
            k += 1;
            d.etiqueta = match destinos[k - 1] {
                DestinoDoCampo::Automatico(c) => c.etiqueta().to_owned(),
                DestinoDoCampo::AMao => etiqueta_livre(&d.etiqueta, k),
            };
        }
        Ok(novo)
    }
}

/// A etiqueta de um campo à mão: a original sem controle e com no máximo 64 caracteres; vazia vira
/// `CAMPO_n`; igual à de um campo automático ganha `_A_MAO`.
fn etiqueta_livre(original: &str, n: usize) -> String {
    let limpa: String = original
        .trim()
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .take(MAX_CARACTERES_DA_ETIQUETA)
        .collect();
    if limpa.trim().is_empty() {
        return format!("CAMPO_{n}");
    }
    if CampoAutomatico::da_etiqueta(&limpa).is_some() {
        return format!("{limpa}_A_MAO");
    }
    limpa
}
