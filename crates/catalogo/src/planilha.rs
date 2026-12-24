//! A planilha Excel do catálogo: três abas (Chapas, Fitas, Ferragens), importadas **inteiras
//! ou nenhuma**.
//!
//! Especificação: `docs/especificacoes/2026-12-04-nucleo-de-chapas.md`, "Cadastro por
//! planilha".
//!
//! # Regras
//!
//! - **O código é a chave.** Importar de novo atualiza o item que tem o mesmo código e sobe a
//!   revisão dele (só quando algum campo mudou). Código novo entra com revisão 1. Código que
//!   não está mais na planilha **sai do catálogo da empresa** (o projeto antigo guarda a cópia
//!   e não muda): a planilha é a fonte do catálogo. Quem quiser só acrescentar um item parte da
//!   planilha exportada ([`exportar`]).
//! - **Tudo ou nada.** Qualquer linha com erro recusa a planilha toda; o erro diz a aba, a
//!   linha (como o Excel numera) e a coluna ([`ErroDeLinha`]).
//! - **Colunas pelo nome do cabeçalho**, não pela posição: a ordem pode mudar e colunas a mais
//!   (anotações da pessoa) são ignoradas, com um aviso. O que está entre parênteses no
//!   cabeçalho não conta (`espessura (mm)` = `espessura`), nem maiúsculas e acentos.
//! - **Medidas em milímetros**, com ponto ou vírgula decimal. Um texto como `2.750` é ambíguo
//!   (2750 ou 2,75?) e é recusado; um número do Excel não tem essa dúvida.
//! - **Ferragens.** `modelo de regra` escolhe o modelo de furação e `medidas` traz só o que
//!   difere do valor inicial do modelo, no formato `campo=valor; campo=valor` (por exemplo
//!   `diametro_caneco=35; distancia_caneco_borda=22,5`). Os nomes dos campos são os do
//!   arquivo do projeto. Tabelas (quantidade por altura, profundidade do tambor) não se
//!   editam pela planilha: ficam com o valor inicial do modelo.
//! - **Ferragem conferida continua conferida** se nenhuma medida da regra mudou; mudou, a
//!   conferência com a ficha técnica se apaga (como no modelo).
//! - **Forma (opcional, só do desenho 3D).** A coluna `forma` da aba Ferragens traz as medidas de
//!   [`FormaFerragem`] no mesmo formato de `medidas`: `perfil=barra; comprimento=160; secao=12`.
//!   Chaves são os nomes dos campos (`perfil`, `comprimento`, `secao`, `afastamento`,
//!   `comprimento_braco`, `altura`, `espessura`, `largura`, `diametro`); o perfil é `barra`,
//!   `alca`, `concha` ou `botao`; medidas são em mm, com ponto ou vírgula, e maiores que zero.
//!   Chave desconhecida, repetida, valor que não é número, valor zero ou negativo e perfil
//!   inválido recusam a linha, com a coluna `forma`. Mudar só a forma sobe a revisão, mas **não**
//!   apaga a conferência (a furação não muda). Sem a coluna, os itens ficam **sem forma**: a
//!   planilha é a fonte do catálogo, então uma planilha antiga reimportada apaga a forma que o
//!   catálogo tinha (e sobe a revisão). A conferência fica, como em todo campo que a planilha não
//!   mudou.
//! - Linha cujo código começa com `EXEMPLO` é a linha de exemplo do modelo de planilha: é
//!   ignorada, com um aviso.
//! - **Códigos em outros sistemas (aba opcional, [`ABA_CODIGOS`]).** Cada linha diz o código que
//!   um item tem numa central ou sistema (`sistema`, `código no sistema`). O item é procurado nas
//!   três abas desta planilha; o `tipo` (chapa, fita ou ferragem) é obrigatório só quando o mesmo
//!   código existe em mais de um tipo. Quem mantém a central escolhe o nome do sistema: duas grafias
//!   da mesma chave ([`chave_do_sistema`]) são o mesmo sistema. A aba ausente mantém os códigos que o
//!   catálogo atual tem; a aba presente é a fonte (vazia apaga). Código não sobe a revisão do item.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use acervo::{Item, Manifesto};
use modelo::{
    AparenciaMaterial, FormaFerragem, ItemFerragem, Material, Medida, OrigemAcervo, PerfilPuxador,
    RegraFuracao, TipoMaterial,
};
use serde_json::Value;

use crate::empresa::{
    CatalogoDaEmpresa, SISTEMA_MARCENARIA_APP, chave_do_sistema, e_marcenaria_app, sem_acento,
    validar_item, validar_material,
};
use crate::previa::TipoDeItem;
use crate::xlsx::{self, Aba, AbaParaEscrever, Celula, ErroXlsx, Limites};

/// Nome da aba de chapas.
pub const ABA_CHAPAS: &str = "Chapas";
/// Nome da aba de fitas.
pub const ABA_FITAS: &str = "Fitas";
/// Nome da aba de ferragens.
pub const ABA_FERRAGENS: &str = "Ferragens";
/// Nome da aba opcional dos códigos em outros sistemas.
pub const ABA_CODIGOS: &str = "Códigos em outros sistemas";

/// Erros do Excel que nunca são código: uma fórmula quebrada não pode virar código de item.
const ERROS_DO_EXCEL: &[&str] = &[
    "#N/A", "#N/D", "#REF!", "#VALUE!", "#VALOR!", "#NAME?", "#NOME?", "#DIV/0!", "#NUM!", "#NÚM!",
    "#NULL!", "#NULO!",
];

/// Aviso de aba ausente: os códigos dos outros sistemas do catálogo atual ficam.
const AVISO_SEM_ABA_DE_CODIGOS: &str = "A planilha não tem a aba \"Códigos em outros sistemas\": \
     os códigos dos outros sistemas que o catálogo atual tem ficam nos itens que continuam; para \
     trocá-los, inclua a aba (a exportação a escreve)";

/// Quantos erros de linha a recusa lista (o resto vem como "e mais N").
const MAXIMO_DE_ERROS: usize = 200;

/// Um erro numa célula da planilha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroDeLinha {
    pub aba: String,
    /// Número da linha como o Excel mostra (a primeira é 1).
    pub linha: usize,
    /// O cabeçalho da coluna (como a planilha o escreve), ou vazio se o erro é da linha.
    pub coluna: String,
    pub motivo: String,
}

impl fmt::Display for ErroDeLinha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.coluna.is_empty() {
            write!(f, "{}, linha {}: {}", self.aba, self.linha, self.motivo)
        } else {
            write!(
                f,
                "{}, linha {}, coluna {:?}: {}",
                self.aba, self.linha, self.coluna, self.motivo
            )
        }
    }
}

/// Por que a planilha não foi importada. **Nada** foi mudado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroPlanilha {
    /// O arquivo não abre como planilha do Excel.
    Arquivo(ErroXlsx),
    /// Falta uma das três abas.
    AbaAusente(&'static str),
    /// Falta uma coluna obrigatória no cabeçalho de uma aba.
    ColunaAusente {
        aba: &'static str,
        coluna: &'static str,
    },
    /// Linhas com erro (a lista inteira, até um máximo), mais quantas não couberam.
    Linhas {
        erros: Vec<ErroDeLinha>,
        omitidos: usize,
    },
}

impl fmt::Display for ErroPlanilha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroPlanilha::Arquivo(e) => e.fmt(f),
            ErroPlanilha::AbaAusente(a) => write!(
                f,
                "a planilha não tem a aba {a:?} (as abas são {ABA_CHAPAS:?}, {ABA_FITAS:?} e \
                 {ABA_FERRAGENS:?})"
            ),
            ErroPlanilha::ColunaAusente { aba, coluna } => {
                write!(f, "a aba {aba:?} não tem a coluna {coluna:?}")
            }
            ErroPlanilha::Linhas { erros, omitidos } => {
                write!(f, "{} erro(s) na planilha", erros.len() + omitidos)?;
                for e in erros.iter().take(5) {
                    write!(f, "; {e}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ErroPlanilha {}

impl From<ErroXlsx> for ErroPlanilha {
    fn from(e: ErroXlsx) -> Self {
        ErroPlanilha::Arquivo(e)
    }
}

/// O que uma planilha válida produz.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanilhaLida {
    /// O catálogo como ficaria (revisões já calculadas contra o catálogo atual).
    pub catalogo: CatalogoDaEmpresa,
    /// Coisas que não impedem a importação mas que a pessoa precisa saber.
    pub avisos: Vec<String>,
}

impl PlanilhaLida {
    /// Roda de novo a herança (revisão e conferência) contra o catálogo `atual`, para a prévia
    /// que já estava aberta acompanhar uma mudança feita no catálogo depois da leitura (por
    /// exemplo, marcar uma ferragem como conferida). Dá o mesmo que ler a planilha de novo contra
    /// `atual`, inclusive a revisão, porque a herança parte do que a planilha traz e não do
    /// resultado de uma passagem anterior. Essa igualdade vale para a mudança que a tela faz (a
    /// conferência no catálogo) e para a planilha que a prévia já lê; se o `atual` mudar de outro
    /// jeito (outra planilha aplicada), a prévia não deve ser refeita por aqui: a tela descarta.
    pub fn refazer_heranca(&mut self, atual: &CatalogoDaEmpresa) {
        herdar_do_atual(&mut self.catalogo, atual);
    }
}

// ------------------------------------------------------------------ colunas

struct Coluna {
    /// Nome de cabeçalho que o programa escreve.
    titulo: &'static str,
    /// Nomes aceitos, já normalizados (ver [`normalizar`]).
    nomes: &'static [&'static str],
    obrigatoria: bool,
}

const fn col(titulo: &'static str, nomes: &'static [&'static str], obrigatoria: bool) -> Coluna {
    Coluna {
        titulo,
        nomes,
        obrigatoria,
    }
}

const COLUNAS_CHAPAS: &[Coluna] = &[
    col("código", &["codigo"], true),
    col("nome", &["nome"], true),
    col("espessura (mm)", &["espessura"], true),
    col("comprimento (mm)", &["comprimento"], true),
    col("largura (mm)", &["largura"], true),
    col("tem veio (sim/não)", &["tem veio", "veio"], true),
    col("refilo (mm)", &["refilo"], false),
    col(
        "cor ou arquivo de textura",
        &["cor ou arquivo de textura", "cor ou textura", "cor"],
        false,
    ),
    col(
        "código no Marcenaria App",
        &["codigo no marcenaria app", "codigo marcenaria app"],
        false,
    ),
    // Opcional: o id de um item do acervo (ex.: `ambientcg/Wood049`). Sem a coluna, nada muda.
    col("aparência", &["aparencia"], false),
];

const COLUNAS_FITAS: &[Coluna] = &[
    col("código", &["codigo"], true),
    col("nome", &["nome"], true),
    col("largura (mm)", &["largura"], true),
    col("espessura (mm)", &["espessura"], true),
    col(
        "cor ou arquivo de textura",
        &["cor ou arquivo de textura", "cor ou textura", "cor"],
        false,
    ),
    col(
        "código da chapa com que combina",
        &[
            "codigo da chapa com que combina",
            "codigo da chapa",
            "combina com",
        ],
        false,
    ),
    col(
        "código no Marcenaria App",
        &["codigo no marcenaria app", "codigo marcenaria app"],
        false,
    ),
    // Opcional: o id de um item do acervo. Fita sem a sua herda a da chapa com que combina.
    col("aparência", &["aparencia"], false),
];

const COLUNAS_FERRAGENS: &[Coluna] = &[
    col("código", &["codigo"], true),
    col("nome", &["nome"], true),
    col("tipo", &["tipo"], true),
    col("unidade", &["unidade"], true),
    col("modelo de regra", &["modelo de regra", "modelo"], true),
    col("medidas da regra", &["medidas da regra", "medidas"], false),
    col("forma", &["forma", "medidas de forma"], false),
    col(
        "peças por unidade",
        &["pecas por unidade", "pecas por kit"],
        false,
    ),
    col(
        "código no Marcenaria App",
        &["codigo no marcenaria app", "codigo marcenaria app"],
        false,
    ),
];

const COLUNAS_CODIGOS: &[Coluna] = &[
    col("tipo (chapa, fita ou ferragem)", &["tipo"], false),
    col("código do item", &["codigo do item"], true),
    col("sistema", &["sistema"], true),
    col("código no sistema", &["codigo no sistema"], true),
];

/// Cabeçalho sem acento, sem maiúscula, sem o que está entre parênteses e com espaços
/// simples: `Espessura (mm)` → `espessura`.
pub fn normalizar(texto: &str) -> String {
    let mut sem_parenteses = String::with_capacity(texto.len());
    let mut fundo = 0u32;
    for c in texto.chars() {
        match c {
            '(' => fundo += 1,
            ')' => fundo = fundo.saturating_sub(1),
            c if fundo == 0 => sem_parenteses.push(c),
            _ => {}
        }
    }
    let mut saida = String::with_capacity(sem_parenteses.len());
    let mut separador = true;
    for c in sem_parenteses.chars().flat_map(char::to_lowercase) {
        let c = sem_acento(c);
        if c.is_alphanumeric() {
            saida.push(c);
            separador = false;
        } else if !separador {
            saida.push(' ');
            separador = true;
        }
    }
    saida.trim_end().to_owned()
}

/// A posição de cada coluna no cabeçalho da aba, a linha do cabeçalho e as colunas que sobram.
struct Mapa {
    cabecalho: usize,
    posicao: Vec<Option<usize>>,
    titulos: Vec<String>,
    sobras: Vec<String>,
}

fn mapear(aba: &Aba, nome_da_aba: &'static str, colunas: &[Coluna]) -> Result<Mapa, ErroPlanilha> {
    let cabecalho = aba
        .linhas
        .iter()
        .position(|l| l.iter().any(|c| !c.valor.trim().is_empty()))
        .ok_or(ErroPlanilha::ColunaAusente {
            aba: nome_da_aba,
            coluna: colunas
                .iter()
                .find(|c| c.obrigatoria)
                .unwrap_or(&colunas[0])
                .titulo,
        })?;
    let nomes: Vec<String> = aba.linhas[cabecalho]
        .iter()
        .map(|c| normalizar(&c.valor))
        .collect();
    let mut usadas = BTreeSet::new();
    let mut posicao = Vec::new();
    let mut titulos = Vec::new();
    for c in colunas {
        let achada = nomes
            .iter()
            .enumerate()
            .find(|(i, n)| !usadas.contains(i) && c.nomes.contains(&n.as_str()))
            .map(|(i, _)| i);
        if let Some(i) = achada {
            usadas.insert(i);
            titulos.push(aba.linhas[cabecalho][i].valor.trim().to_owned());
        } else {
            if c.obrigatoria {
                return Err(ErroPlanilha::ColunaAusente {
                    aba: nome_da_aba,
                    coluna: c.titulo,
                });
            }
            titulos.push(c.titulo.to_owned());
        }
        posicao.push(achada);
    }
    let sobras = aba.linhas[cabecalho]
        .iter()
        .enumerate()
        .filter(|(i, c)| !usadas.contains(i) && !c.valor.trim().is_empty())
        .map(|(_, c)| c.valor.trim().to_owned())
        .collect();
    Ok(Mapa {
        cabecalho,
        posicao,
        titulos,
        sobras,
    })
}

// ------------------------------------------------------------------ leitura de células

struct Erros {
    lista: Vec<ErroDeLinha>,
    omitidos: usize,
}

impl Erros {
    fn novo() -> Self {
        Erros {
            lista: Vec::new(),
            omitidos: 0,
        }
    }

    fn adicionar(&mut self, erro: ErroDeLinha) {
        if self.lista.len() < MAXIMO_DE_ERROS {
            self.lista.push(erro);
        } else {
            self.omitidos += 1;
        }
    }
}

/// Uma linha de dados com a ajuda para ler as colunas e anotar os erros.
struct Linha<'a> {
    aba: &'static str,
    /// Número da linha no Excel (1 = primeira).
    numero: usize,
    celulas: &'a [Celula],
    mapa: &'a Mapa,
    erros: &'a mut Erros,
    com_erro: bool,
}

impl Linha<'_> {
    fn erro(&mut self, coluna: usize, motivo: impl Into<String>) {
        self.com_erro = true;
        self.erros.adicionar(ErroDeLinha {
            aba: self.aba.to_owned(),
            linha: self.numero,
            coluna: self.mapa.titulos[coluna].clone(),
            motivo: motivo.into(),
        });
    }

    fn celula(&self, coluna: usize) -> Option<&Celula> {
        let i = self.mapa.posicao[coluna]?;
        self.celulas.get(i).filter(|c| !c.valor.trim().is_empty())
    }

    /// Texto da coluna; `None` se vazia (obrigatória vazia anota o erro).
    fn texto(&mut self, coluna: usize, obrigatoria: bool) -> Option<String> {
        match self.celula(coluna) {
            Some(c) => Some(c.valor.trim().to_owned()),
            None => {
                if obrigatoria {
                    self.erro(coluna, "está vazia");
                }
                None
            }
        }
    }

    fn codigo(&mut self, coluna: usize) -> Option<String> {
        let t = self.texto(coluna, true)?;
        if t.chars().count() > 64 {
            self.erro(coluna, "o código passa de 64 caracteres");
            return None;
        }
        if t.chars().any(char::is_control) {
            self.erro(coluna, "o código tem caractere de controle");
            return None;
        }
        Some(t)
    }

    fn medida(
        &mut self,
        coluna: usize,
        minimo: f64,
        maximo: f64,
        minimo_incluso: bool,
    ) -> Option<Medida> {
        let c = self.celula(coluna)?.clone();
        match ler_mm(&c) {
            Ok(v) => {
                let dentro = (v > minimo || (minimo_incluso && v == minimo)) && v <= maximo;
                if !dentro {
                    self.erro(
                        coluna,
                        format!(
                            "{} está fora do que vale ({}{} a {} mm)",
                            c.valor.trim(),
                            if minimo_incluso { "" } else { "mais que " },
                            numero_curto(minimo),
                            numero_curto(maximo)
                        ),
                    );
                    return None;
                }
                let m = Medida::de_mm(v);
                if m.is_none() {
                    self.erro(coluna, "medida fora da faixa");
                }
                m
            }
            Err(motivo) => {
                self.erro(coluna, motivo);
                None
            }
        }
    }

    /// Sim/não. Vazia vale `padrao` se houver; senão é erro.
    fn sim_nao(&mut self, coluna: usize, padrao: Option<bool>) -> Option<bool> {
        let Some(c) = self.celula(coluna).cloned() else {
            if padrao.is_none() {
                self.erro(coluna, "está vazia (escreva sim ou não)");
            }
            return padrao;
        };
        match ler_sim_nao(&c.valor) {
            Some(b) => Some(b),
            None => {
                self.erro(coluna, format!("{:?} não é sim nem não", c.valor.trim()));
                None
            }
        }
    }

    fn cor(&mut self, coluna: usize) -> Option<[u8; 3]> {
        let c = self.celula(coluna)?.clone();
        let t = c.valor.trim().trim_start_matches('#');
        if t.len() == 6
            && t.chars().all(|c| c.is_ascii_hexdigit())
            && let Ok(v) = u32::from_str_radix(t, 16)
        {
            return Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        self.erro(
            coluna,
            format!(
                "{:?} não é uma cor no formato #RRGGBB (textura por arquivo ainda não é \
                 aceita pela planilha)",
                c.valor.trim()
            ),
        );
        None
    }

    fn codigos_externos(&mut self, coluna: usize) -> BTreeMap<String, String> {
        let mut mapa = BTreeMap::new();
        if let Some(t) = self.texto(coluna, false) {
            mapa.insert(SISTEMA_MARCENARIA_APP.to_owned(), t);
        }
        mapa
    }

    /// Texto de uma coluna obrigatória da aba de códigos (`código do item`, `sistema`), aparado
    /// (espaço nas pontas some, como nas outras abas), com as recusas de [`motivo_de_texto`].
    /// Vazia anota "está vazia".
    fn texto_de_referencia(&mut self, coluna: usize) -> Option<String> {
        let Some(c) = self.celula(coluna) else {
            self.erro(coluna, "está vazia");
            return None;
        };
        let texto = c.valor.trim().to_owned();
        match motivo_de_texto(&texto) {
            Some(motivo) => {
                self.erro(coluna, motivo);
                None
            }
            None => Some(texto),
        }
    }

    /// `código no sistema`: texto com as recusas de [`motivo_de_texto`]; número só se tiver até 15
    /// dígitos (sem o zero à esquerda, que o Excel perde: quem quiser zero digita a célula como texto).
    fn codigo_no_sistema(&mut self, coluna: usize) -> Option<String> {
        let Some(c) = self.celula(coluna).cloned() else {
            self.erro(coluna, "está vazia");
            return None;
        };
        if c.e_texto {
            let texto = c.valor.trim().to_owned();
            return match motivo_de_texto(&texto) {
                Some(motivo) => {
                    self.erro(coluna, motivo);
                    None
                }
                None => Some(texto),
            };
        }
        let digitos = c.valor.trim();
        if !digitos.is_empty() && digitos.len() <= 15 && digitos.chars().all(|d| d.is_ascii_digit())
        {
            return Some(digitos.to_owned());
        }
        self.erro(
            coluna,
            format!(
                "{} não é só dígitos (até 15): formate a coluna como texto",
                c.valor.trim()
            ),
        );
        None
    }
}

/// O que um texto de referência não pode ter (código do item, sistema, código no sistema), já
/// aparado: mais de 64 caracteres, controle, ou um erro do Excel.
fn motivo_de_texto(t: &str) -> Option<String> {
    if t.chars().count() > 64 {
        return Some("passa de 64 caracteres".to_owned());
    }
    if t.chars().any(char::is_control) {
        return Some("tem caractere de controle".to_owned());
    }
    if ERROS_DO_EXCEL.contains(&t.to_uppercase().as_str()) {
        return Some(format!(
            "{t:?} é um erro de fórmula do Excel, não um valor: confira a célula"
        ));
    }
    None
}

/// O texto da coluna (sem espaço nas pontas), ou `None` se a célula está vazia.
fn texto_da_coluna(celulas: &[Celula], mapa: &Mapa, coluna: usize) -> Option<String> {
    mapa.posicao[coluna]
        .and_then(|i| celulas.get(i))
        .map(|c| c.valor.trim())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// A linha de exemplo, pelo código (a coluna dada, que nem sempre é a primeira).
fn e_exemplo_na_coluna(celulas: &[Celula], mapa: &Mapa, coluna: usize) -> bool {
    mapa.posicao[coluna]
        .and_then(|i| celulas.get(i))
        .is_some_and(|c| normalizar(&c.valor).starts_with("exemplo"))
}

/// Os textos de código que cada aba tem (das linhas que não são de exemplo, mesmo as que têm erro):
/// a aba de códigos acha o item por aqui, para não dar um segundo erro ao item que já tem o dele.
#[derive(Default)]
struct Brutos {
    chapas: BTreeSet<String>,
    fitas: BTreeSet<String>,
    ferragens: BTreeSet<String>,
}

/// Uma linha válida da aba de códigos em outros sistemas.
struct CodigoExterno {
    linha: usize,
    tipo: TipoDeItem,
    codigo: String,
    /// O sistema como a planilha escreveu.
    sistema: String,
    /// A chave do sistema ([`chave_do_sistema`]); o Marcenaria App vira [`SISTEMA_MARCENARIA_APP`].
    chave: String,
    valor: String,
}

/// O tipo que a coluna `tipo` da aba de códigos aceita.
fn tipo_da_planilha(texto: &str) -> Option<TipoDeItem> {
    match normalizar(texto).as_str() {
        "chapa" => Some(TipoDeItem::Chapa),
        "fita" => Some(TipoDeItem::Fita),
        "ferragem" => Some(TipoDeItem::Ferragem),
        _ => None,
    }
}

/// O tipo de um material do catálogo (chapa ou fita).
fn tipo_de_material(m: &Material) -> TipoDeItem {
    match m.tipo {
        TipoMaterial::Fita { .. } => TipoDeItem::Fita,
        _ => TipoDeItem::Chapa,
    }
}

/// De que tipo é o item do código: o declarado (que tem de existir na aba desse tipo), ou, sem
/// declaração, o único tipo que tem esse código. Código em mais de um tipo pede o tipo.
fn tipo_do_item(
    brutos: &Brutos,
    codigo: &str,
    declarado: Option<TipoDeItem>,
) -> Result<TipoDeItem, String> {
    let em = |t: TipoDeItem| match t {
        TipoDeItem::Chapa => brutos.chapas.contains(codigo),
        TipoDeItem::Fita => brutos.fitas.contains(codigo),
        TipoDeItem::Ferragem => brutos.ferragens.contains(codigo),
    };
    let nome = |t: TipoDeItem| match t {
        TipoDeItem::Chapa => "chapa",
        TipoDeItem::Fita => "fita",
        TipoDeItem::Ferragem => "ferragem",
    };
    let tipos = [TipoDeItem::Chapa, TipoDeItem::Fita, TipoDeItem::Ferragem];
    let nao_achou = format!(
        "o item {codigo:?} não está nas abas {ABA_CHAPAS}, {ABA_FITAS} e {ABA_FERRAGENS} desta planilha"
    );
    match declarado {
        Some(t) if em(t) => Ok(t),
        Some(t) => match tipos.into_iter().find(|o| em(*o)) {
            Some(outro) => Err(format!(
                "o item {codigo:?} é {} nesta planilha, não {}",
                nome(outro),
                nome(t)
            )),
            None => Err(nao_achou),
        },
        None => {
            let achados: Vec<TipoDeItem> = tipos.into_iter().filter(|t| em(*t)).collect();
            match achados.as_slice() {
                [unico] => Ok(*unico),
                [] => Err(nao_achou),
                _ => Err(format!(
                    "o código {codigo:?} existe em mais de um tipo (chapa, fita ou ferragem): \
                     escreva o tipo na coluna \"tipo\""
                )),
            }
        }
    }
}

/// Lê as linhas da aba de códigos. Só devolve as linhas que valem; cada erro vai para `erros`
/// (a planilha inteira é recusada se houver algum). O item é conferido depois, em `anexar_codigos`.
fn ler_codigos_externos(
    aba: &Aba,
    mapa: &Mapa,
    brutos: &Brutos,
    erros: &mut Erros,
    avisos: &mut Vec<String>,
) -> Vec<CodigoExterno> {
    let mut lidos = Vec::new();
    let mut vistos: BTreeMap<(TipoDeItem, String, String), usize> = BTreeMap::new();
    let mut digitados_como_numero = Vec::new();
    let linhas = aba
        .linhas
        .iter()
        .enumerate()
        .skip(mapa.cabecalho + 1)
        .filter(|(_, l)| l.iter().any(|c| !c.valor.trim().is_empty()))
        .map(|(i, l)| (i + 1, l));
    for (numero, celulas) in linhas {
        if e_exemplo_na_coluna(celulas, mapa, 1) {
            avisos.push(format!(
                "Aba {ABA_CODIGOS}, linha {numero}: linha de exemplo ignorada"
            ));
            continue;
        }
        let mut l = Linha {
            aba: ABA_CODIGOS,
            numero,
            celulas,
            mapa,
            erros: &mut *erros,
            com_erro: false,
        };
        // `tipo` é opcional; `None` externo = a célula tem um tipo que não existe.
        let declarado: Option<Option<TipoDeItem>> = match l.texto(0, false) {
            None => Some(None),
            Some(t) => match tipo_da_planilha(&t) {
                Some(tipo) => Some(Some(tipo)),
                None => {
                    l.erro(0, format!("{t:?} não é chapa, fita nem ferragem"));
                    None
                }
            },
        };
        let codigo = l.texto_de_referencia(1);
        let sistema = l.texto_de_referencia(2);
        let numero_sem_texto = l.celula(3).is_some_and(|c| !c.e_texto);
        let valor = l.codigo_no_sistema(3);
        let tipo = match (&codigo, declarado) {
            (Some(c), Some(d)) => match tipo_do_item(brutos, c, d) {
                Ok(t) => Some(t),
                Err(motivo) => {
                    l.erro(1, motivo);
                    None
                }
            },
            _ => None,
        };
        if l.com_erro {
            continue;
        }
        let (Some(codigo), Some(sistema), Some(valor), Some(tipo)) = (codigo, sistema, valor, tipo)
        else {
            continue;
        };
        if numero_sem_texto {
            digitados_como_numero.push(numero);
        }
        let chave = chave_do_sistema(&sistema);
        let chave = if e_marcenaria_app(&chave) {
            SISTEMA_MARCENARIA_APP.to_owned()
        } else {
            chave
        };
        if let Some(antes) = vistos.insert((tipo, codigo.clone(), chave.clone()), numero) {
            erros.adicionar(ErroDeLinha {
                aba: ABA_CODIGOS.to_owned(),
                linha: numero,
                coluna: "sistema".into(),
                motivo: format!(
                    "o item {codigo:?} já tem código no sistema {sistema:?} (na linha {antes})"
                ),
            });
            continue;
        }
        lidos.push(CodigoExterno {
            linha: numero,
            tipo,
            codigo,
            sistema,
            chave,
            valor,
        });
    }
    if !digitados_como_numero.is_empty() {
        avisos.push(aviso_de_codigos_como_numero(&digitados_como_numero));
    }
    lidos
}

/// Quantas linhas o aviso dos códigos digitados como número cita, antes do "e mais N".
const LINHAS_CITADAS: usize = 10;

/// O aviso dos códigos da aba que vieram como número: a linha (ou as linhas, até [`LINHAS_CITADAS`]).
/// O Excel tira o zero à esquerda e troca por número o que parece data ou potência.
fn aviso_de_codigos_como_numero(linhas: &[usize]) -> String {
    const MOTIVO: &str = "confira, porque o Excel tira os zeros à esquerda e troca por número o que \
         parece data (12/05) ou potência (1E5)";
    match linhas {
        [unica] => format!("código digitado como número na linha {unica}: {MOTIVO}"),
        _ => format!(
            "códigos digitados como número nas linhas {}: {MOTIVO}",
            lista_com_e_mais(linhas.iter().map(usize::to_string).collect())
        ),
    }
}

/// Os itens numa frase (`A, B e C`). Passando de [`LINHAS_CITADAS`], cita os primeiros e diz
/// `e mais N`.
fn lista_com_e_mais(itens: Vec<String>) -> String {
    let total = itens.len();
    if total > LINHAS_CITADAS {
        let primeiros: Vec<String> = itens.into_iter().take(LINHAS_CITADAS).collect();
        return format!("{} e mais {}", primeiros.join(", "), total - LINHAS_CITADAS);
    }
    match itens.split_last() {
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
        None => String::new(),
    }
}

/// A grafia de cada sistema: a que o catálogo atual já usa para a chave; se ele não tem, a
/// primeira da planilha. (O Marcenaria App não tem grafia: é sempre [`SISTEMA_MARCENARIA_APP`].)
fn grafias_dos_sistemas(
    lidos: &[CodigoExterno],
    atual: &CatalogoDaEmpresa,
) -> BTreeMap<String, String> {
    let mut grafias = BTreeMap::new();
    let mapas = atual
        .materiais
        .iter()
        .map(|m| &m.codigos_externos)
        .chain(atual.itens.iter().map(|i| &i.codigos_externos));
    for mapa in mapas {
        for sistema in mapa.keys().filter(|s| s.as_str() != SISTEMA_MARCENARIA_APP) {
            grafias
                .entry(chave_do_sistema(sistema))
                .or_insert_with(|| sistema.clone());
        }
    }
    for c in lidos.iter().filter(|c| c.chave != SISTEMA_MARCENARIA_APP) {
        grafias
            .entry(c.chave.clone())
            .or_insert_with(|| c.sistema.clone());
    }
    grafias
}

/// Põe os códigos lidos nos itens (o mapa de cada um). Conferências: o Marcenaria App da coluna do
/// item e o da aba não podem ser dois valores; e a grafia trocada avisa. Um item que não entrou
/// (erro na aba dele) fica de fora, sem segundo erro.
fn anexar_codigos(
    lidos: &[CodigoExterno],
    grafias: &BTreeMap<String, String>,
    atual: &CatalogoDaEmpresa,
    materiais: &mut [(usize, &'static str, Material)],
    itens: &mut [(usize, ItemFerragem)],
    erros: &mut Erros,
    avisos: &mut Vec<String>,
) {
    // Um aviso por grafia trocada (na ordem em que aparece na planilha), com as linhas que a usam.
    let mut trocadas: Vec<GrafiaTrocada> = Vec::new();
    for c in lidos {
        let marcenaria = c.chave == SISTEMA_MARCENARIA_APP;
        let sistema = if marcenaria {
            SISTEMA_MARCENARIA_APP.to_owned()
        } else {
            grafias
                .get(&c.chave)
                .cloned()
                .unwrap_or_else(|| c.sistema.clone())
        };
        if !marcenaria && sistema != c.sistema {
            match trocadas.iter_mut().find(|g| g.lida == c.sistema) {
                Some(g) => g.linhas += 1,
                None => trocadas.push(GrafiaTrocada {
                    lida: c.sistema.clone(),
                    usada: sistema.clone(),
                    do_catalogo: grafia_do_catalogo(atual, &c.chave),
                    linhas: 1,
                }),
            }
        }
        let alvo = match c.tipo {
            TipoDeItem::Ferragem => itens
                .iter_mut()
                .find(|(_, i)| i.codigo == c.codigo)
                .map(|(_, i)| &mut i.codigos_externos),
            tipo => materiais
                .iter_mut()
                .find(|(_, _, m)| m.codigo == c.codigo && tipo_de_material(m) == tipo)
                .map(|(_, _, m)| &mut m.codigos_externos),
        };
        let Some(mapa) = alvo else {
            continue;
        };
        let antes = mapa.get(&sistema).cloned();
        match antes {
            Some(antes) if marcenaria && antes != c.valor => erros.adicionar(ErroDeLinha {
                aba: ABA_CODIGOS.to_owned(),
                linha: c.linha,
                coluna: "sistema".into(),
                motivo: format!(
                    "o item {:?} tem o código no Marcenaria App {antes:?} na coluna dele e {:?} \
                     aqui: deixe um só",
                    c.codigo, c.valor
                ),
            }),
            Some(_) if marcenaria => {}
            _ => {
                mapa.insert(sistema, c.valor.clone());
            }
        }
    }
    for g in trocadas {
        let de_onde = if g.do_catalogo {
            "o nome que o catálogo já usa"
        } else {
            "a primeira grafia dele nesta planilha"
        };
        avisos.push(format!(
            "o sistema {:?} foi lido como {:?}, {de_onde} ({})",
            g.lida,
            g.usada,
            if g.linhas == 1 {
                "1 linha".to_owned()
            } else {
                format!("{} linhas", g.linhas)
            }
        ));
    }
}

/// Uma grafia da planilha que a importação trocou pela do sistema (ver [`anexar_codigos`]).
struct GrafiaTrocada {
    /// Como a planilha escreveu.
    lida: String,
    /// A que vale.
    usada: String,
    /// Se a grafia que vale é a do catálogo atual (senão, a primeira da planilha).
    do_catalogo: bool,
    linhas: usize,
}

/// O catálogo atual já usa este sistema (chave) com alguma grafia, fora o Marcenaria App.
fn grafia_do_catalogo(atual: &CatalogoDaEmpresa, chave: &str) -> bool {
    atual
        .materiais
        .iter()
        .map(|m| &m.codigos_externos)
        .chain(atual.itens.iter().map(|i| &i.codigos_externos))
        .flat_map(|mapa| mapa.keys())
        .any(|s| s.as_str() != SISTEMA_MARCENARIA_APP && chave_do_sistema(s) == chave)
}

/// Aba de códigos ausente: os códigos dos outros sistemas do catálogo atual ficam nos itens que
/// continuam (casados por material ou ferragem e código). Devolve se o catálogo atual tinha algum
/// desses códigos (só então vale o aviso).
fn manter_codigos_do_atual(
    materiais: &mut [(usize, &'static str, Material)],
    itens: &mut [(usize, ItemFerragem)],
    atual: &CatalogoDaEmpresa,
) -> bool {
    let fora_do_marcenaria = |mapa: &BTreeMap<String, String>| {
        mapa.iter()
            .filter(|(s, _)| s.as_str() != SISTEMA_MARCENARIA_APP)
            .map(|(s, v)| (s.clone(), v.clone()))
            .collect::<Vec<_>>()
    };
    for (_, _, m) in materiais.iter_mut() {
        if let Some(antigo) = atual.material(&m.codigo) {
            m.codigos_externos
                .extend(fora_do_marcenaria(&antigo.codigos_externos));
        }
    }
    for (_, i) in itens.iter_mut() {
        if let Some(antigo) = atual.item(&i.codigo) {
            i.codigos_externos
                .extend(fora_do_marcenaria(&antigo.codigos_externos));
        }
    }
    atual
        .materiais
        .iter()
        .map(|m| &m.codigos_externos)
        .chain(atual.itens.iter().map(|i| &i.codigos_externos))
        .any(|mapa| mapa.keys().any(|s| s.as_str() != SISTEMA_MARCENARIA_APP))
}

/// Mesma medida de material: chapa com a mesma espessura, comprimento, largura e veio; fita com a
/// mesma largura e espessura. Outro tipo não tem medida que compare (o mesmo critério do `editor`
/// ao trazer os códigos para o projeto).
fn mesma_medida_material(a: &Material, b: &Material) -> bool {
    match (&a.tipo, &b.tipo) {
        (
            TipoMaterial::Chapa {
                espessura: e1,
                comprimento: c1,
                largura: l1,
                tem_veio: v1,
                ..
            },
            TipoMaterial::Chapa {
                espessura: e2,
                comprimento: c2,
                largura: l2,
                tem_veio: v2,
                ..
            },
        ) => e1 == e2 && c1 == c2 && l1 == l2 && v1 == v2,
        (
            TipoMaterial::Fita {
                largura: l1,
                espessura: e1,
                ..
            },
            TipoMaterial::Fita {
                largura: l2,
                espessura: e2,
                ..
            },
        ) => l1 == l2 && e1 == e2,
        (TipoMaterial::Outro, TipoMaterial::Outro) => true,
        _ => false,
    }
}

/// Mesma ferragem quanto à medida: regra de furação, unidade e peças por unidade.
fn mesma_medida_item(a: &ItemFerragem, b: &ItemFerragem) -> bool {
    a.regra == b.regra && a.unidade == b.unidade && a.pecas_por_unidade == b.pecas_por_unidade
}

/// Os códigos dos itens que mudaram de medida e que a aba ausente **mantém** (o catálogo atual
/// tem para eles código de outro sistema). Só entram os que vão ficar com o código de antes.
fn codigos_com_medida_mudada(
    materiais: &[(usize, &'static str, Material)],
    itens: &[(usize, ItemFerragem)],
    atual: &CatalogoDaEmpresa,
) -> Vec<String> {
    let tem_codigo_de_fora =
        |mapa: &BTreeMap<String, String>| mapa.keys().any(|s| s.as_str() != SISTEMA_MARCENARIA_APP);
    let mut codigos = Vec::new();
    for (_, _, m) in materiais {
        if let Some(antigo) = atual.material(&m.codigo)
            && tem_codigo_de_fora(&antigo.codigos_externos)
            && !mesma_medida_material(antigo, m)
        {
            codigos.push(m.codigo.clone());
        }
    }
    for (_, i) in itens {
        if let Some(antigo) = atual.item(&i.codigo)
            && tem_codigo_de_fora(&antigo.codigos_externos)
            && !mesma_medida_item(antigo, i)
        {
            codigos.push(i.codigo.clone());
        }
    }
    codigos
}

/// O aviso dos itens que mudaram de medida e mantiveram o código (até [`LINHAS_CITADAS`] citados).
fn aviso_de_medida_mudada(codigos: &[String]) -> Option<String> {
    if codigos.is_empty() {
        return None;
    }
    let lista = lista_com_e_mais(codigos.to_vec());
    Some(if codigos.len() == 1 {
        format!(
            "mudou de medida e manteve o código de outros sistemas: {lista}. Confira se o código \
             ainda serve"
        )
    } else {
        format!(
            "mudaram de medida e mantiveram o código de outros sistemas: {lista}. Confira se o \
             código ainda serve"
        )
    })
}

fn numero_curto(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}").replace('.', ",")
    }
}

fn ler_sim_nao(texto: &str) -> Option<bool> {
    match normalizar(texto).as_str() {
        "sim" | "s" | "1" | "x" | "verdadeiro" | "true" | "yes" => Some(true),
        "nao" | "n" | "0" | "falso" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// Lê uma medida em milímetros de uma célula. Aceita `18`, `18,5`, `18.5`, `1.234,5` e o `mm`
/// no fim. Texto como `2.750` (um ponto e três dígitos, sem vírgula) é ambíguo e é recusado.
fn ler_mm(celula: &Celula) -> Result<f64, String> {
    let bruto = celula.valor.trim();
    let sem_unidade = bruto
        .strip_suffix("mm")
        .or_else(|| bruto.strip_suffix("MM"))
        .unwrap_or(bruto)
        .trim();
    let so_digitos_e_ponto = !sem_unidade.contains(',')
        && sem_unidade.matches('.').count() == 1
        && sem_unidade.split_once('.').is_some_and(|(a, b)| {
            !a.is_empty()
                && a.len() <= 3
                && b.len() == 3
                && a.chars().chain(b.chars()).all(|c| c.is_ascii_digit())
        });
    if celula.e_texto && so_digitos_e_ponto {
        return Err(format!(
            "{bruto:?} é ambíguo (2750 ou 2,75?): escreva sem o ponto de milhar (2750) ou com \
             vírgula decimal (2,75)"
        ));
    }
    let texto: String = if sem_unidade.contains(',') {
        sem_unidade.replace('.', "").replace(',', ".")
    } else {
        sem_unidade.to_owned()
    };
    let valor: f64 = texto
        .parse()
        .map_err(|_| format!("{bruto:?} não é um número"))?;
    if !valor.is_finite() {
        return Err(format!("{bruto:?} não é um número"));
    }
    Ok(valor)
}

// ------------------------------------------------------------------ leitura das abas

/// Lê a planilha e devolve o catálogo novo (as revisões e as conferências já calculadas contra
/// `atual`), ou a recusa inteira. `acervo` é o manifesto do acervo instalado (`None` se não há): a
/// coluna "Aparência" precisa dele para conferir os ids.
pub fn ler(
    bytes: &[u8],
    atual: &CatalogoDaEmpresa,
    acervo: Option<&Manifesto>,
) -> Result<PlanilhaLida, ErroPlanilha> {
    let pasta = xlsx::ler(bytes, &Limites::default())?;
    let aba_chapas = pasta
        .aba(ABA_CHAPAS)
        .ok_or(ErroPlanilha::AbaAusente(ABA_CHAPAS))?;
    let aba_fitas = pasta
        .aba(ABA_FITAS)
        .ok_or(ErroPlanilha::AbaAusente(ABA_FITAS))?;
    let aba_ferragens = pasta
        .aba(ABA_FERRAGENS)
        .ok_or(ErroPlanilha::AbaAusente(ABA_FERRAGENS))?;
    let mapa_chapas = mapear(aba_chapas, ABA_CHAPAS, COLUNAS_CHAPAS)?;
    let mapa_fitas = mapear(aba_fitas, ABA_FITAS, COLUNAS_FITAS)?;
    let mapa_ferragens = mapear(aba_ferragens, ABA_FERRAGENS, COLUNAS_FERRAGENS)?;
    let aba_codigos = pasta.aba(ABA_CODIGOS);
    let mapa_codigos = aba_codigos
        .map(|aba| mapear(aba, ABA_CODIGOS, COLUNAS_CODIGOS))
        .transpose()?;

    let mut erros = Erros::novo();
    let mut avisos = Vec::new();
    let mut abas_com_sobras = vec![
        (ABA_CHAPAS, &mapa_chapas),
        (ABA_FITAS, &mapa_fitas),
        (ABA_FERRAGENS, &mapa_ferragens),
    ];
    if let Some(mapa) = &mapa_codigos {
        abas_com_sobras.push((ABA_CODIGOS, mapa));
    }
    for (nome, mapa) in abas_com_sobras {
        for s in &mapa.sobras {
            avisos.push(format!(
                "Aba {nome}: a coluna {s:?} não é do catálogo e foi ignorada"
            ));
        }
    }

    let mut materiais: Vec<(usize, &'static str, Material)> = Vec::new();
    let mut itens: Vec<(usize, ItemFerragem)> = Vec::new();
    // Os códigos de cada aba, para achar o item da aba de códigos (mesmo o de linha com erro).
    let mut brutos = Brutos::default();

    let linhas_de_dados = |aba: &Aba, mapa: &Mapa| -> Vec<(usize, Vec<Celula>)> {
        aba.linhas
            .iter()
            .enumerate()
            .skip(mapa.cabecalho + 1)
            .filter(|(_, l)| l.iter().any(|c| !c.valor.trim().is_empty()))
            .map(|(i, l)| (i + 1, l.clone()))
            .collect()
    };
    let e_exemplo = |celulas: &[Celula], mapa: &Mapa| {
        mapa.posicao[0]
            .and_then(|i| celulas.get(i))
            .is_some_and(|c| normalizar(&c.valor).starts_with("exemplo"))
    };

    for (numero, celulas) in linhas_de_dados(aba_chapas, &mapa_chapas) {
        if e_exemplo(&celulas, &mapa_chapas) {
            avisos.push(format!(
                "Aba {ABA_CHAPAS}, linha {numero}: linha de exemplo ignorada"
            ));
            continue;
        }
        brutos
            .chapas
            .extend(texto_da_coluna(&celulas, &mapa_chapas, 0));
        let mut l = Linha {
            aba: ABA_CHAPAS,
            numero,
            celulas: &celulas,
            mapa: &mapa_chapas,
            erros: &mut erros,
            com_erro: false,
        };
        let codigo = l.codigo(0);
        let nome = l.texto(1, true);
        let espessura = l.medida(2, 0.0, 100.0, false);
        let comprimento = l.medida(3, 0.0, 10_000.0, false);
        let largura = l.medida(4, 0.0, 10_000.0, false);
        let tem_veio = l.sim_nao(5, None);
        let refilo = l.medida(6, 0.0, 100.0, true).or(Some(Medida::ZERO));
        let cor = l.cor(7);
        let externos = l.codigos_externos(8);
        let aparencia = aparencia_do_acervo(&mut l, 9, acervo);
        for (c, v) in [(2, espessura), (3, comprimento), (4, largura)] {
            if v.is_none() && l.celula(c).is_none() {
                l.erro(c, "está vazia");
            }
        }
        if l.com_erro {
            continue;
        }
        materiais.push((
            numero,
            ABA_CHAPAS,
            Material {
                nome: nome.expect("conferido"),
                codigo: codigo.expect("conferido"),
                revisao: 1,
                codigos_externos: externos,
                tipo: TipoMaterial::Chapa {
                    espessura: espessura.expect("conferido"),
                    comprimento: comprimento.expect("conferido"),
                    largura: largura.expect("conferido"),
                    tem_veio: tem_veio.expect("conferido"),
                    refilo: refilo.expect("conferido"),
                },
                cor,
                textura: None,
                aparencia: aparencia.flatten().map(aparencia_de_item),
            },
        ));
    }

    for (numero, celulas) in linhas_de_dados(aba_fitas, &mapa_fitas) {
        if e_exemplo(&celulas, &mapa_fitas) {
            avisos.push(format!(
                "Aba {ABA_FITAS}, linha {numero}: linha de exemplo ignorada"
            ));
            continue;
        }
        brutos
            .fitas
            .extend(texto_da_coluna(&celulas, &mapa_fitas, 0));
        let mut l = Linha {
            aba: ABA_FITAS,
            numero,
            celulas: &celulas,
            mapa: &mapa_fitas,
            erros: &mut erros,
            com_erro: false,
        };
        let codigo = l.codigo(0);
        let nome = l.texto(1, true);
        let largura = l.medida(2, 0.0, 200.0, false);
        let espessura = l.medida(3, 0.0, 10.0, false);
        let cor = l.cor(4);
        let combina = l.texto(5, false);
        let externos = l.codigos_externos(6);
        let aparencia = aparencia_do_acervo(&mut l, 7, acervo);
        for (c, v) in [(2, largura), (3, espessura)] {
            if v.is_none() && l.celula(c).is_none() {
                l.erro(c, "está vazia");
            }
        }
        if l.com_erro {
            continue;
        }
        materiais.push((
            numero,
            ABA_FITAS,
            Material {
                nome: nome.expect("conferido"),
                codigo: codigo.expect("conferido"),
                revisao: 1,
                codigos_externos: externos,
                tipo: TipoMaterial::Fita {
                    largura: largura.expect("conferido"),
                    espessura: espessura.expect("conferido"),
                    combina_com: combina,
                },
                cor,
                textura: None,
                aparencia: aparencia.flatten().map(aparencia_de_item),
            },
        ));
    }

    for (numero, celulas) in linhas_de_dados(aba_ferragens, &mapa_ferragens) {
        if e_exemplo(&celulas, &mapa_ferragens) {
            avisos.push(format!(
                "Aba {ABA_FERRAGENS}, linha {numero}: linha de exemplo ignorada"
            ));
            continue;
        }
        brutos
            .ferragens
            .extend(texto_da_coluna(&celulas, &mapa_ferragens, 0));
        let mut l = Linha {
            aba: ABA_FERRAGENS,
            numero,
            celulas: &celulas,
            mapa: &mapa_ferragens,
            erros: &mut erros,
            com_erro: false,
        };
        let codigo = l.codigo(0);
        let nome = l.texto(1, true);
        let tipo = l.texto(2, true);
        let unidade = l.texto(3, true);
        let modelo = l.texto(4, true);
        let medidas = l.texto(5, false);
        let forma = match l.texto(6, false) {
            Some(t) => match forma_da_planilha(&t) {
                Ok(f) => f,
                Err(motivo) => {
                    l.erro(6, motivo);
                    FormaFerragem::default()
                }
            },
            None => FormaFerragem::default(),
        };
        let pecas = l.texto(7, false);
        let externos = l.codigos_externos(8);
        let regra = match modelo {
            Some(m) => match regra_da_planilha(&m, medidas.as_deref()) {
                Ok(r) => Some(r),
                Err((coluna, motivo)) => {
                    l.erro(coluna, motivo);
                    None
                }
            },
            None => None,
        };
        let pecas_por_unidade = match pecas {
            None => Some(1u32),
            Some(t) => match t.trim().parse::<u32>() {
                Ok(n) if (1..=1000).contains(&n) => Some(n),
                _ => {
                    l.erro(7, format!("{t:?} não é um número inteiro de 1 a 1000"));
                    None
                }
            },
        };
        if l.com_erro {
            continue;
        }
        // O trilho do motor é um conjunto de duas metades (a de cima e a de baixo, uma ferragem
        // gerada cada): com outra quantidade de peças por unidade a lista de compras sairia
        // errada (2 conjuntos por frente com o valor 1).
        if matches!(regra, Some(RegraFuracao::Trilho(_))) && pecas_por_unidade != Some(2) {
            avisos.push(format!(
                "Aba {ABA_FERRAGENS}, linha {numero}: o trilho de correr é comprado como um \
                 conjunto de 2 peças (a de cima e a de baixo): confira se \"Peças por unidade\" \
                 devia ser 2 (está {})",
                pecas_por_unidade.unwrap_or(1)
            ));
        }
        itens.push((
            numero,
            ItemFerragem {
                forma,
                nome: nome.expect("conferido"),
                codigo: codigo.expect("conferido"),
                revisao: 1,
                tipo: tipo.expect("conferido"),
                unidade: unidade.expect("conferido"),
                pecas_por_unidade: pecas_por_unidade.expect("conferido"),
                codigos_externos: externos,
                regra: regra.expect("conferido"),
                conferido_em: None,
            },
        ));
    }

    // Fita sem aparência própria herda a da chapa com que combina, quando a chapa tem a do acervo.
    let aparencias_das_chapas: BTreeMap<String, AparenciaMaterial> = materiais
        .iter()
        .filter(|(_, _, m)| m.e_chapa())
        .filter_map(|(_, _, m)| m.aparencia.clone().map(|a| (m.codigo.clone(), a)))
        .collect();
    for (_, _, m) in &mut materiais {
        if m.aparencia.is_some() {
            continue;
        }
        if let TipoMaterial::Fita {
            combina_com: Some(chapa),
            ..
        } = &m.tipo
            && let Some(a) = aparencias_das_chapas.get(chapa)
        {
            m.aparencia = Some(a.clone());
        }
    }

    // Códigos repetidos, fita sem chapa, e a conferência do modelo do projeto (medidas das
    // regras). Só depois de ler tudo: o erro de uma linha não esconde o das outras.
    let mut vistos: BTreeMap<&str, usize> = BTreeMap::new();
    for (numero, aba, m) in &materiais {
        if let Some(antes) = vistos.insert(m.codigo.as_str(), *numero) {
            erros.adicionar(ErroDeLinha {
                aba: (*aba).to_owned(),
                linha: *numero,
                coluna: "código".into(),
                motivo: format!(
                    "o código {:?} já foi usado (na linha {antes}); chapas e fitas não repetem código",
                    m.codigo
                ),
            });
        }
    }
    let chapas: BTreeSet<&str> = materiais
        .iter()
        .filter(|(_, _, m)| m.e_chapa())
        .map(|(_, _, m)| m.codigo.as_str())
        .collect();
    for (numero, aba, m) in &materiais {
        if let TipoMaterial::Fita {
            combina_com: Some(chapa),
            ..
        } = &m.tipo
            && !chapas.contains(chapa.as_str())
        {
            erros.adicionar(ErroDeLinha {
                aba: (*aba).to_owned(),
                linha: *numero,
                coluna: "código da chapa com que combina".into(),
                motivo: format!("{chapa:?} não é o código de nenhuma chapa da aba {ABA_CHAPAS}"),
            });
        }
        if let Err(motivo) = validar_material(m) {
            erros.adicionar(ErroDeLinha {
                aba: (*aba).to_owned(),
                linha: *numero,
                coluna: String::new(),
                motivo,
            });
        }
    }
    let mut vistos: BTreeMap<&str, usize> = BTreeMap::new();
    for (numero, i) in &itens {
        if let Some(antes) = vistos.insert(i.codigo.as_str(), *numero) {
            erros.adicionar(ErroDeLinha {
                aba: ABA_FERRAGENS.to_owned(),
                linha: *numero,
                coluna: "código".into(),
                motivo: format!("o código {:?} já foi usado (na linha {antes})", i.codigo),
            });
        }
        if let Err(motivo) = validar_item(i) {
            erros.adicionar(ErroDeLinha {
                aba: ABA_FERRAGENS.to_owned(),
                linha: *numero,
                coluna: "medidas da regra".into(),
                motivo,
            });
        }
    }

    // Os códigos em outros sistemas: a aba é a fonte quando existe; sem ela, o catálogo atual
    // mantém os seus. Depois das três abas, porque o item é procurado nelas.
    match (aba_codigos, &mapa_codigos) {
        (Some(aba), Some(mapa)) => {
            let lidos = ler_codigos_externos(aba, mapa, &brutos, &mut erros, &mut avisos);
            let grafias = grafias_dos_sistemas(&lidos, atual);
            anexar_codigos(
                &lidos,
                &grafias,
                atual,
                &mut materiais,
                &mut itens,
                &mut erros,
                &mut avisos,
            );
        }
        _ => {
            let com_medida_mudada = codigos_com_medida_mudada(&materiais, &itens, atual);
            if manter_codigos_do_atual(&mut materiais, &mut itens, atual) {
                avisos.push(AVISO_SEM_ABA_DE_CODIGOS.to_owned());
            }
            if let Some(aviso) = aviso_de_medida_mudada(&com_medida_mudada) {
                avisos.push(aviso);
            }
        }
    }

    if !erros.lista.is_empty() {
        return Err(ErroPlanilha::Linhas {
            erros: erros.lista,
            omitidos: erros.omitidos,
        });
    }

    let mut catalogo = CatalogoDaEmpresa {
        materiais: materiais.into_iter().map(|(_, _, m)| m).collect(),
        itens: itens.into_iter().map(|(_, i)| i).collect(),
        ..CatalogoDaEmpresa::default()
    };
    herdar_do_atual(&mut catalogo, atual);
    Ok(PlanilhaLida { catalogo, avisos })
}

/// O que a recusa de uma célula "Aparência" com texto livre diz à pessoa (planilha antiga).
const AVISO_COLUNA_APARENCIA: &str = "a coluna \"Aparência\" agora recebe o código de um item do \
     acervo (ex.: ambientcg/Wood049); se esta planilha é antiga e a coluna tem outro texto, \
     apague ou renomeie a coluna";

/// A coluna "Aparência": o id de um item do acervo. Célula vazia: `Some(None)` (sem aparência do
/// acervo). Preenchida: tem de existir no manifesto instalado e ser de categoria de material; senão a
/// linha é recusada (`None`, com o erro anotado). Sem acervo instalado, a coluna preenchida é erro.
fn aparencia_do_acervo<'m>(
    l: &mut Linha<'_>,
    coluna: usize,
    acervo: Option<&'m Manifesto>,
) -> Option<Option<&'m Item>> {
    let Some(id) = l.texto(coluna, false) else {
        return Some(None);
    };
    // Texto sem a forma `fonte/codigo` é, quase sempre, a coluna "Aparência" de uma planilha antiga
    // (de antes de ela receber o código do acervo): a mensagem diz o que a coluna é agora.
    let sem_forma_de_codigo = !id.contains('/');
    let Some(manifesto) = acervo else {
        let motivo = if sem_forma_de_codigo {
            format!("o acervo não está instalado; {AVISO_COLUNA_APARENCIA}")
        } else {
            "o acervo não está instalado".to_owned()
        };
        l.erro(coluna, motivo);
        return None;
    };
    match manifesto.itens.iter().find(|item| item.id == id) {
        None => {
            let motivo = if sem_forma_de_codigo {
                format!("{id:?} não é código de item do acervo; {AVISO_COLUNA_APARENCIA}")
            } else {
                format!("aparência {id:?} não existe no acervo instalado")
            };
            l.erro(coluna, motivo);
            None
        }
        Some(item) if !item.categoria.e_material() => {
            l.erro(
                coluna,
                format!(
                    "aparência {id:?} não é de material (é {}); só material tem aparência",
                    item.categoria.nome()
                ),
            );
            None
        }
        Some(item) => Some(Some(item)),
    }
}

/// A aparência que uma cópia do catálogo leva do item do acervo: a origem (id, revisão e licença), o
/// tamanho físico e os valores (rugosidade, metal, transparência). As imagens não vêm aqui: só entram
/// no projeto ao copiar o material.
fn aparencia_de_item(item: &Item) -> AparenciaMaterial {
    let valores = item.valores;
    AparenciaMaterial {
        acervo: Some(OrigemAcervo {
            id: item.id.clone(),
            revisao: item.revisao,
            licenca: item.licenca.clone(),
        }),
        tamanho_mm: item.tamanho_mm,
        rugosidade: valores.and_then(|v| v.rugosidade),
        metalico: valores.and_then(|v| v.metal),
        transparencia: valores.and_then(|v| v.transparencia),
        ..AparenciaMaterial::default()
    }
}

/// Revisão e conferência: o que já existe no catálogo atual com o mesmo código fica com a
/// revisão dele, e sobe um quando mudou algum campo. Um código que saiu e voltou continua da
/// última revisão que teve (a revisão nunca desce nem repete).
///
/// Os códigos em outros sistemas **não** contam para a revisão: código não muda a peça, e uma
/// revisão nova faria o projeto ganhar um segundo material igual (a mesma chapa partida em dois no
/// plano de corte). O catálogo novo leva os códigos novos com a revisão antiga.
fn herdar_do_atual(novo: &mut CatalogoDaEmpresa, atual: &CatalogoDaEmpresa) {
    let mut removidos = atual.revisoes_de_removidos.clone();
    for m in &mut novo.materiais {
        let chave = format!("m:{}", m.codigo);
        if let Some(antes) = atual.material(&m.codigo) {
            removidos.remove(&chave);
            let mut igual = m.clone();
            igual.revisao = antes.revisao;
            igual.codigos_externos = antes.codigos_externos.clone();
            m.revisao = if &igual == antes {
                antes.revisao
            } else {
                antes.revisao.saturating_add(1)
            };
        } else {
            // Não está em `atual`: entra como item novo, com a revisão que uma leitura nova daria
            // (a última de quando saiu, mais um, ou 1). Sem isto, a revisão de quando ele estava
            // no catálogo antigo ficaria para trás.
            m.revisao = removidos
                .remove(&chave)
                .map_or(1, |ultima| ultima.saturating_add(1));
        }
    }
    for i in &mut novo.itens {
        let chave = format!("f:{}", i.codigo);
        if let Some(antes) = atual.item(&i.codigo) {
            removidos.remove(&chave);
            i.conferido_em = antes.conferido_em.clone();
            i.sem_conferencia_se_regra_mudou(antes);
            let mut igual = i.clone();
            igual.revisao = antes.revisao;
            igual.codigos_externos = antes.codigos_externos.clone();
            i.revisao = if &igual == antes {
                antes.revisao
            } else {
                antes.revisao.saturating_add(1)
            };
        } else {
            // Não está em `atual`: sai da herança como item novo. A conferência é zerada (um item
            // novo não traz marca) e a revisão é a que uma leitura nova daria (ver o ramo acima).
            i.conferido_em = None;
            i.revisao = removidos
                .remove(&chave)
                .map_or(1, |ultima| ultima.saturating_add(1));
        }
    }
    // O que estava no catálogo e saiu: guarda a revisão para o caso de voltar.
    for antes in &atual.materiais {
        if novo.material(&antes.codigo).is_none() {
            let e = removidos.entry(format!("m:{}", antes.codigo)).or_insert(0);
            *e = (*e).max(antes.revisao);
        }
    }
    for antes in &atual.itens {
        if novo.item(&antes.codigo).is_none() {
            let e = removidos.entry(format!("f:{}", antes.codigo)).or_insert(0);
            *e = (*e).max(antes.revisao);
        }
    }
    novo.revisoes_de_removidos = removidos;
}

// ------------------------------------------------------------------ regras de furação

/// Os modelos de regra que a planilha aceita, pelo nome normalizado (com `_`).
fn regra_inicial(modelo: &str) -> Option<RegraFuracao> {
    Some(match modelo {
        "minifix" => RegraFuracao::minifix(),
        "cavilha" => RegraFuracao::cavilha(),
        "parafuso_montagem" => RegraFuracao::parafuso_montagem(),
        "dobradica_caneco" | "dobradica" => RegraFuracao::dobradica_caneco(),
        "corredica_telescopica" | "corredica" => RegraFuracao::corredica_telescopica(),
        "suporte_prateleira" | "suporte" => RegraFuracao::suporte_prateleira(),
        "puxador" => RegraFuracao::puxador(),
        "pistao" => RegraFuracao::pistao(),
        "trilho" => RegraFuracao::trilho(),
        "sem_usinagem" => RegraFuracao::sem_usinagem(),
        "dobradica_de_ligacao" | "ligacao" => RegraFuracao::dobradica_de_ligacao(),
        // As três ferragens de canto são o mesmo modelo (`ferragem_de_canto`) com o tipo de cada
        // uma e os valores iniciais da tabela desse tipo.
        "carrossel" => RegraFuracao::carrossel(),
        "meia_lua" => RegraFuracao::meia_lua(),
        "canto_magico" => RegraFuracao::canto_magico(),
        "tubo_cabideiro" | "cabideiro" => RegraFuracao::tubo_cabideiro(),
        "suporte_cabideiro" => RegraFuracao::suporte_cabideiro(),
        _ => return None,
    })
}

/// Os modelos, para a mensagem de erro.
pub const MODELOS_DE_REGRA: &[&str] = &[
    "minifix",
    "cavilha",
    "parafuso_montagem",
    "dobradica_caneco",
    "corredica_telescopica",
    "suporte_prateleira",
    "puxador",
    "pistao",
    "trilho",
    "sem_usinagem",
    "dobradica_de_ligacao",
    "carrossel",
    "meia_lua",
    "canto_magico",
    "tubo_cabideiro",
    "suporte_cabideiro",
];

fn chave_normalizada(texto: &str) -> String {
    normalizar(texto).replace(' ', "_")
}

/// Monta a regra: o valor inicial do modelo com as medidas da planilha por cima. O erro traz
/// o índice da coluna a que se refere (4 = modelo, 5 = medidas).
fn regra_da_planilha(modelo: &str, medidas: Option<&str>) -> Result<RegraFuracao, (usize, String)> {
    let chave = chave_normalizada(modelo);
    let inicial = regra_inicial(&chave).ok_or_else(|| {
        (
            4,
            format!(
                "o modelo de regra {modelo:?} não existe (os modelos são: {})",
                MODELOS_DE_REGRA.join(", ")
            ),
        )
    })?;
    let Some(medidas) = medidas.filter(|m| !m.trim().is_empty()) else {
        return Ok(inicial);
    };
    // Na ferragem de canto, `tipo=...` troca o tipo e a base passa a ser a tabela desse tipo (e
    // não a do modelo da linha): `tipo=meia_lua` em uma linha de carrossel dá a meia-lua inicial.
    let inicial = match inicial {
        RegraFuracao::FerragemDeCanto(_) => {
            let tipo = medidas.split(';').map(str::trim).find_map(|par| {
                let (nome, valor) = par.split_once('=')?;
                (chave_normalizada(nome) == "tipo").then(|| chave_normalizada(valor))
            });
            match tipo {
                Some(t) => regra_inicial(&t)
                    .filter(|r| matches!(r, RegraFuracao::FerragemDeCanto(_)))
                    .ok_or_else(|| {
                        (
                            5,
                            format!("tipo: {t:?} não é carrossel, meia_lua nem canto_magico"),
                        )
                    })?,
                None => inicial,
            }
        }
        outra => outra,
    };
    let mut json = serde_json::to_value(&inicial).expect("a regra vira JSON");
    let objeto = json.as_object_mut().expect("a regra é um objeto");
    for par in medidas.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (nome, valor) = par.split_once('=').ok_or_else(|| {
            (
                5,
                format!(
                    "{par:?} não está no formato campo=valor (separe os pares com ponto e vírgula)"
                ),
            )
        })?;
        let nome = chave_normalizada(nome);
        let editaveis = || {
            objeto
                .iter()
                .filter(|(k, v)| k.as_str() != "modelo" && !v.is_array() && !v.is_object())
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let atual = objeto
            .get(&nome)
            .filter(|_| nome != "modelo")
            .ok_or_else(|| {
                (
                    5,
                    format!(
                        "o campo {nome:?} não existe na regra {chave} (os campos são: {})",
                        editaveis()
                    ),
                )
            })?;
        let novo = match atual {
            Value::Bool(_) => ler_sim_nao(valor)
                .map(Value::Bool)
                .ok_or_else(|| (5, format!("{nome}: {:?} não é sim nem não", valor.trim())))?,
            Value::Number(n) if n.is_u64() => {
                let v: u64 = valor.trim().parse().map_err(|_| {
                    (
                        5,
                        format!("{nome}: {:?} não é um número inteiro", valor.trim()),
                    )
                })?;
                Value::from(v)
            }
            Value::Number(_) => {
                let v = ler_mm(&Celula::texto(valor)).map_err(|m| (5, format!("{nome}: {m}")))?;
                Value::from(v)
            }
            Value::String(_) => Value::String(chave_normalizada(valor)),
            Value::Array(_) => {
                return Err((
                    5,
                    format!(
                        "{nome}: tabelas não se editam pela planilha (fica o valor inicial do \
                         modelo; os campos editáveis são: {})",
                        editaveis()
                    ),
                ));
            }
            _ => return Err((5, format!("{nome}: campo que a planilha não edita"))),
        };
        objeto.insert(nome, novo);
    }
    serde_json::from_value(json).map_err(|e| (5, format!("as medidas não formam uma regra: {e}")))
}

/// Os campos de [`FormaFerragem`] que a planilha aceita, na ordem em que a exportação os escreve.
const CAMPOS_DA_FORMA: &[&str] = &[
    "perfil",
    "comprimento",
    "secao",
    "afastamento",
    "comprimento_braco",
    "altura",
    "espessura",
    "largura",
    "diametro",
];

/// Lê a coluna `forma`: pares `campo=valor` separados por ponto e vírgula, como as `medidas`.
/// Vazia vale a forma padrão (sem nenhuma medida). Qualquer erro recusa a linha: o motivo diz
/// o que está errado, e a linha vai com a coluna `forma`.
fn forma_da_planilha(texto: &str) -> Result<FormaFerragem, String> {
    let mut forma = FormaFerragem::default();
    let mut vistos = BTreeSet::new();
    for par in texto.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (nome, valor) = par.split_once('=').ok_or_else(|| {
            format!("{par:?} não está no formato campo=valor (separe os pares com ponto e vírgula)")
        })?;
        let nome = chave_normalizada(nome);
        let valor = valor.trim();
        if !CAMPOS_DA_FORMA.contains(&nome.as_str()) {
            return Err(format!(
                "o campo {nome:?} não existe na forma (os campos são: {})",
                CAMPOS_DA_FORMA.join(", ")
            ));
        }
        if !vistos.insert(nome.clone()) {
            return Err(format!("o campo {nome:?} aparece mais de uma vez"));
        }
        if nome == "perfil" {
            forma.perfil = Some(match chave_normalizada(valor).as_str() {
                "barra" => PerfilPuxador::Barra,
                "alca" => PerfilPuxador::Alca,
                "concha" => PerfilPuxador::Concha,
                "botao" => PerfilPuxador::Botao,
                _ => {
                    return Err(format!(
                        "perfil: {valor:?} não é barra, alca, concha nem botao"
                    ));
                }
            });
            continue;
        }
        let medida = medida_da_forma(&nome, valor)?;
        match nome.as_str() {
            "comprimento" => forma.comprimento = Some(medida),
            "secao" => forma.secao = Some(medida),
            "afastamento" => forma.afastamento = Some(medida),
            "comprimento_braco" => forma.comprimento_braco = Some(medida),
            "altura" => forma.altura = Some(medida),
            "espessura" => forma.espessura = Some(medida),
            "largura" => forma.largura = Some(medida),
            "diametro" => forma.diametro = Some(medida),
            // O nome já foi conferido em `CAMPOS_DA_FORMA`; um campo novo ali sem destino aqui
            // recusa a linha em vez de derrubar o programa.
            outro => return Err(format!("o campo {outro:?} não tem destino na forma")),
        }
    }
    Ok(forma)
}

/// Uma medida da forma em mm: decimal com ponto ou vírgula, maior que zero e dentro da faixa.
fn medida_da_forma(nome: &str, valor: &str) -> Result<Medida, String> {
    let mm = ler_mm(&Celula::texto(valor)).map_err(|motivo| format!("{nome}: {motivo}"))?;
    if mm <= 0.0 {
        return Err(format!("{nome}: {valor:?} precisa ser maior que zero"));
    }
    Medida::de_mm(mm).ok_or_else(|| format!("{nome}: {valor:?} está fora da faixa"))
}

/// A forma como a planilha escreve: só o que está presente, na ordem de [`CAMPOS_DA_FORMA`].
/// Vazia quando não há nenhuma medida (a célula fica em branco).
fn forma_texto(forma: &FormaFerragem) -> String {
    let mut pares = Vec::new();
    if let Some(perfil) = forma.perfil {
        let nome = match perfil {
            PerfilPuxador::Barra => "barra",
            PerfilPuxador::Alca => "alca",
            PerfilPuxador::Concha => "concha",
            PerfilPuxador::Botao => "botao",
        };
        pares.push(format!("perfil={nome}"));
    }
    let medidas = [
        ("comprimento", forma.comprimento),
        ("secao", forma.secao),
        ("afastamento", forma.afastamento),
        ("comprimento_braco", forma.comprimento_braco),
        ("altura", forma.altura),
        ("espessura", forma.espessura),
        ("largura", forma.largura),
        ("diametro", forma.diametro),
    ];
    for (nome, valor) in medidas {
        if let Some(m) = valor {
            pares.push(format!("{nome}={}", numero_curto(m.mm())));
        }
    }
    pares.join("; ")
}

/// As medidas que diferem do valor inicial do modelo, no formato da planilha. O segundo
/// valor é `false` quando a regra também difere em tabela (que a planilha não carrega).
fn medidas_da_regra(regra: &RegraFuracao) -> (String, bool) {
    let json = serde_json::to_value(regra).expect("a regra vira JSON");
    let Some(inicial) = regra_inicial(&nome_do_modelo_na_planilha(&json)) else {
        return (String::new(), false);
    };
    let inicial = serde_json::to_value(inicial).expect("a regra vira JSON");
    let (Some(a), Some(b)) = (json.as_object(), inicial.as_object()) else {
        return (String::new(), true);
    };
    let mut pares = Vec::new();
    let mut so_escalares = true;
    for (k, v) in a {
        if k == "modelo" || b.get(k) == Some(v) {
            continue;
        }
        match v {
            Value::Bool(x) => pares.push(format!("{k}={}", if *x { "sim" } else { "não" })),
            Value::Number(n) if n.is_u64() => pares.push(format!("{k}={n}")),
            Value::Number(n) => {
                // Com vírgula decimal: como texto, `0.125` seria lido como ambíguo.
                let f = n.as_f64().unwrap_or_default();
                let texto = if f.fract() == 0.0 {
                    format!("{f:.0}")
                } else {
                    format!("{f}").replace('.', ",")
                };
                pares.push(format!("{k}={texto}"));
            }
            Value::String(s) => pares.push(format!("{k}={s}")),
            _ => so_escalares = false,
        }
    }
    (pares.join("; "), so_escalares)
}

/// O nome do modelo de regra como a planilha escreve: o da regra, e na ferragem de canto o do
/// tipo (`carrossel`, `meia_lua` ou `canto_magico`), que é o que a planilha aceita.
fn nome_do_modelo_na_planilha(json: &Value) -> String {
    let modelo = json
        .get("modelo")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if modelo == "ferragem_de_canto" {
        json.get("tipo")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    } else {
        modelo.to_owned()
    }
}

// ------------------------------------------------------------------ escrita

fn mm_texto(m: Medida) -> String {
    format!("{}", m.mm())
}

fn num(texto: impl Into<String>) -> Celula {
    Celula::numero(texto)
}

fn txt(texto: impl Into<String>) -> Celula {
    Celula::texto(texto)
}

fn sim_nao(b: bool) -> Celula {
    txt(if b { "sim" } else { "não" })
}

fn cor_texto(cor: Option<[u8; 3]>) -> Celula {
    match cor {
        Some([r, g, b]) => txt(format!("#{r:02X}{g:02X}{b:02X}")),
        None => Celula::default(),
    }
}

fn externo(codigos: &BTreeMap<String, String>) -> Celula {
    codigos
        .get(SISTEMA_MARCENARIA_APP)
        .map(txt)
        .unwrap_or_default()
}

fn cabecalho(colunas: &[Coluna]) -> Vec<Celula> {
    colunas.iter().map(|c| txt(c.titulo)).collect()
}

const LARGURAS_CHAPAS: &[f64] = &[16.0, 28.0, 15.0, 17.0, 14.0, 18.0, 12.0, 26.0, 24.0, 22.0];
const LARGURAS_FITAS: &[f64] = &[16.0, 28.0, 14.0, 15.0, 26.0, 30.0, 24.0, 22.0];
const LARGURAS_FERRAGENS: &[f64] = &[16.0, 28.0, 16.0, 10.0, 24.0, 48.0, 30.0, 18.0, 24.0];
const LARGURAS_CODIGOS: &[f64] = &[24.0, 20.0, 28.0, 22.0];

fn montar(
    chapas: &[Vec<Celula>],
    fitas: &[Vec<Celula>],
    ferragens: &[Vec<Celula>],
    codigos: &[Vec<Celula>],
) -> Vec<u8> {
    xlsx::escrever(&[
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: chapas,
            larguras: LARGURAS_CHAPAS,
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: fitas,
            larguras: LARGURAS_FITAS,
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: ferragens,
            larguras: LARGURAS_FERRAGENS,
        },
        AbaParaEscrever {
            nome: ABA_CODIGOS,
            linhas: codigos,
            larguras: LARGURAS_CODIGOS,
        },
    ])
}

/// Os códigos de um item na ordem dos sistemas pela chave ([`chave_do_sistema`]), como o catálogo
/// os lista (e não pela ordem dos bytes do nome, em que "acme" vem depois de "Zeta").
fn em_ordem_de_sistema(mapa: &BTreeMap<String, String>) -> Vec<(&String, &String)> {
    let mut pares: Vec<(&String, &String)> = mapa.iter().collect();
    pares.sort_by(|(a, _), (b, _)| {
        chave_do_sistema(a)
            .cmp(&chave_do_sistema(b))
            .then_with(|| a.cmp(b))
    });
    pares
}

/// Célula de texto, ou em branco quando o texto é vazio.
fn texto_ou_vazio(texto: &str) -> Celula {
    if texto.is_empty() {
        Celula::default()
    } else {
        txt(texto)
    }
}

/// O modelo de planilha em branco: os cabeçalhos certos, uma linha de exemplo por aba (as
/// linhas de exemplo são ignoradas na importação) e as ferragens genéricas da aba Ferragens.
///
/// As genéricas são linhas **reais**, sem nome de marca, com as medidas públicas típicas (os
/// valores iniciais das regras). **Nunca vêm conferidas**: a planilha não tem coluna de
/// conferência, e o FB009 segue bloqueando a exportação de usinagem até alguém conferir cada
/// uma com a ficha técnica do fabricante.
pub fn modelo_em_branco() -> Vec<u8> {
    let mut chapas = vec![cabecalho(COLUNAS_CHAPAS)];
    chapas.push(vec![
        txt("EXEMPLO-MDF18"),
        txt("MDF Branco 18 mm"),
        num("18"),
        num("2750"),
        num("1850"),
        txt("não"),
        num("10"),
        txt("#ECE8E0"),
        txt("MA-0001"),
    ]);
    let mut fitas = vec![cabecalho(COLUNAS_FITAS)];
    fitas.push(vec![
        txt("EXEMPLO-FITA22"),
        txt("Fita branca 22 × 0,45"),
        num("22"),
        num("0.45"),
        txt("#ECE8E0"),
        txt("EXEMPLO-MDF18"),
        txt("MA-0002"),
    ]);
    let mut ferragens = vec![cabecalho(COLUNAS_FERRAGENS)];
    ferragens.push(vec![
        txt("EXEMPLO-DOBRADICA"),
        txt("Dobradiça caneco 35 mm"),
        txt("dobradiça"),
        txt("un"),
        txt("dobradica_caneco"),
        txt("diametro_caneco=35; distancia_caneco_borda=22,5"),
        Celula::default(),
        num("1"),
        txt("MA-0003"),
    ]);
    let codigos = vec![
        cabecalho(COLUNAS_CODIGOS),
        vec![
            txt("chapa"),
            txt("EXEMPLO-MDF18"),
            txt("Central de corte (exemplo)"),
            txt("EXEMPLO-0001"),
        ],
    ];
    // Colunas: código, nome, tipo, unidade, modelo de regra, medidas, forma, peças, código no
    // Marcenaria App.
    let genericas: [[&str; 6]; 7] = [
        [
            "GEN-DOB35-RETA",
            "Dobradiça caneco 35 reta, genérica",
            "dobradiça",
            "un",
            "dobradica_caneco",
            "sobreposicao=total",
        ],
        [
            "GEN-DOB35-CURVA",
            "Dobradiça caneco 35 curva (meia sobreposição), genérica",
            "dobradiça",
            "un",
            "dobradica_caneco",
            "sobreposicao=meia",
        ],
        [
            "GEN-DOB35-SUPERCURVA",
            "Dobradiça caneco 35 supercurva (embutida), genérica",
            "dobradiça",
            "un",
            "dobradica_caneco",
            "sobreposicao=embutida",
        ],
        [
            "GEN-CORR-45",
            "Corrediça telescópica 45 mm, genérica, par",
            "corrediça",
            "par",
            "corredica_telescopica",
            "",
        ],
        [
            "GEN-PUX-128",
            "Puxador barra 128 mm, genérico",
            "puxador",
            "un",
            "puxador",
            "",
        ],
        [
            "GEN-PUX-96",
            "Puxador alça 96 mm, genérico",
            "puxador",
            "un",
            "puxador",
            "entre_furos=96",
        ],
        [
            "GEN-PUX-BOTAO",
            "Puxador botão, genérico",
            "puxador",
            "un",
            "puxador",
            "entre_furos=0",
        ],
    ];
    let formas = [
        "",
        "",
        "",
        "altura=45; espessura=12,7",
        "perfil=barra; comprimento=160; secao=12; afastamento=30",
        "perfil=alca",
        "perfil=botao",
    ];
    let pecas = ["1", "1", "1", "2", "1", "1", "1"];
    for ((g, forma), pecas) in genericas.iter().zip(formas).zip(pecas) {
        ferragens.push(vec![
            txt(g[0]),
            txt(g[1]),
            txt(g[2]),
            txt(g[3]),
            txt(g[4]),
            texto_ou_vazio(g[5]),
            texto_ou_vazio(forma),
            num(pecas),
            Celula::default(),
        ]);
    }
    montar(&chapas, &fitas, &ferragens, &codigos)
}

/// A célula "Aparência" do material: o id do item do acervo, quando a cópia tem origem nele.
fn aparencia_celula(m: &Material) -> Celula {
    m.aparencia
        .as_ref()
        .and_then(|a| a.acervo.as_ref())
        .map(|origem| txt(&origem.id))
        .unwrap_or_default()
}

/// A célula "Aparência" de uma fita. Fica vazia quando a aparência da fita é a mesma da chapa com
/// que ela combina: a leitura só herda essa aparência quando a célula está vazia, então preencher
/// a célula congelaria a herança (a mudança de aparência da chapa deixaria de chegar à fita).
fn aparencia_celula_da_fita(
    catalogo: &CatalogoDaEmpresa,
    m: &Material,
    combina_com: Option<&str>,
) -> Celula {
    let herdada = combina_com
        .and_then(|codigo| catalogo.materiais.iter().find(|c| c.codigo == codigo))
        .is_some_and(|chapa| chapa.aparencia.is_some() && chapa.aparencia == m.aparencia);
    if herdada {
        Celula::default()
    } else {
        aparencia_celula(m)
    }
}

/// Se o material tem tamanho ou valores (rugosidade, metal, transparência) diferentes dos que o
/// item do acervo instalado daria. A planilha não leva esses valores: ao reler, valem os do acervo.
fn ajustado_fora_do_acervo(m: &Material, acervo: Option<&Manifesto>) -> bool {
    let (Some(aparencia), Some(manifesto)) = (&m.aparencia, acervo) else {
        return false;
    };
    let Some(origem) = &aparencia.acervo else {
        return false;
    };
    let Some(item) = manifesto.itens.iter().find(|item| item.id == origem.id) else {
        return false;
    };
    let do_acervo = aparencia_de_item(item);
    aparencia.tamanho_mm != do_acervo.tamanho_mm
        || aparencia.rugosidade != do_acervo.rugosidade
        || aparencia.metalico != do_acervo.metalico
        || aparencia.transparencia != do_acervo.transparencia
}

/// O catálogo atual como planilha (para editar e importar de novo). O segundo valor lista o
/// que a planilha **não** consegue carregar (tabelas de regra diferentes do valor inicial,
/// textura por arquivo, aparência do render, ajustes de tamanho e valores em relação ao acervo):
/// importar essa planilha devolveria o valor inicial. `acervo` é o manifesto instalado (`None` se
/// não há), para avisar dos ajustes.
pub fn exportar(
    catalogo: &CatalogoDaEmpresa,
    acervo: Option<&Manifesto>,
) -> (Vec<u8>, Vec<String>) {
    let mut avisos = Vec::new();
    let mut chapas = vec![cabecalho(COLUNAS_CHAPAS)];
    let mut fitas = vec![cabecalho(COLUNAS_FITAS)];
    for m in &catalogo.materiais {
        if m.textura.is_some() {
            avisos.push(format!(
                "O material {:?} tem textura por arquivo, que a planilha não carrega",
                m.codigo
            ));
        }
        // A origem no acervo vai na coluna "Aparência"; o resto (tamanho e valores) vem do manifesto
        // ao reler. Só o que a planilha não diz (padrão, reflexo, mapas, ou aparência sem origem) avisa.
        if let Some(a) = &m.aparencia
            && (a.acervo.is_none()
                || a.padrao.is_some()
                || a.reflexo.is_some()
                || a.mapas.is_some())
        {
            avisos.push(format!(
                "O material {:?} tem aparência do render (padrão, rugosidade, metal), que a \
                 planilha não carrega",
                m.codigo
            ));
        }
        if !matches!(m.tipo, TipoMaterial::Outro) && ajustado_fora_do_acervo(m, acervo) {
            avisos.push(format!(
                "O material {:?} tem tamanho ou valores de aparência (rugosidade, metal, \
                 transparência) diferentes dos do acervo instalado: a planilha não os leva, e ao \
                 reler valem os do acervo",
                m.codigo
            ));
        }
        match &m.tipo {
            TipoMaterial::Chapa {
                espessura,
                comprimento,
                largura,
                tem_veio,
                refilo,
            } => chapas.push(vec![
                txt(&m.codigo),
                txt(&m.nome),
                num(mm_texto(*espessura)),
                num(mm_texto(*comprimento)),
                num(mm_texto(*largura)),
                sim_nao(*tem_veio),
                num(mm_texto(*refilo)),
                cor_texto(m.cor),
                externo(&m.codigos_externos),
                aparencia_celula(m),
            ]),
            TipoMaterial::Fita {
                largura,
                espessura,
                combina_com,
            } => fitas.push(vec![
                txt(&m.codigo),
                txt(&m.nome),
                num(mm_texto(*largura)),
                num(mm_texto(*espessura)),
                cor_texto(m.cor),
                combina_com.as_deref().map(txt).unwrap_or_default(),
                externo(&m.codigos_externos),
                aparencia_celula_da_fita(catalogo, m, combina_com.as_deref()),
            ]),
            TipoMaterial::Outro => avisos.push(format!(
                "O material {:?} não é chapa nem fita e não vai para a planilha",
                m.codigo
            )),
        }
    }
    let mut ferragens = vec![cabecalho(COLUNAS_FERRAGENS)];
    for i in &catalogo.itens {
        let (medidas, so_escalares) = medidas_da_regra(&i.regra);
        if !so_escalares {
            avisos.push(format!(
                "A ferragem {:?} tem tabela de regra diferente do valor inicial, que a planilha \
                 não carrega",
                i.codigo
            ));
        }
        let modelo = serde_json::to_value(&i.regra)
            .map(|v| nome_do_modelo_na_planilha(&v))
            .unwrap_or_default();
        ferragens.push(vec![
            txt(&i.codigo),
            txt(&i.nome),
            txt(&i.tipo),
            txt(&i.unidade),
            txt(modelo),
            if medidas.is_empty() {
                Celula::default()
            } else {
                txt(medidas)
            },
            match forma_texto(&i.forma) {
                texto if texto.is_empty() => Celula::default(),
                texto => txt(texto),
            },
            num(i.pecas_por_unidade.to_string()),
            externo(&i.codigos_externos),
        ]);
    }
    // Códigos em outros sistemas: chapas, depois fitas, depois ferragens, na ordem do catálogo; o
    // Marcenaria App segue na coluna dele, e um valor em branco não vai (a leitura o recusaria).
    let mut codigos = vec![cabecalho(COLUNAS_CODIGOS)];
    let itens_com_codigo = catalogo
        .chapas()
        .chain(catalogo.fitas())
        .map(|m| {
            (
                if m.e_fita() { "fita" } else { "chapa" },
                &m.codigo,
                &m.codigos_externos,
            )
        })
        .chain(
            catalogo
                .itens
                .iter()
                .map(|i| ("ferragem", &i.codigo, &i.codigos_externos)),
        );
    for (tipo, codigo, mapa) in itens_com_codigo {
        for (sistema, valor) in em_ordem_de_sistema(mapa) {
            if sistema == SISTEMA_MARCENARIA_APP
                || sistema.trim().is_empty()
                || valor.trim().is_empty()
            {
                continue;
            }
            codigos.push(vec![txt(tipo), txt(codigo), txt(sistema), txt(valor)]);
        }
    }
    (montar(&chapas, &fitas, &ferragens, &codigos), avisos)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn normalizar_cabecalhos() {
        assert_eq!(normalizar("Espessura (mm)"), "espessura");
        assert_eq!(
            normalizar("  Código  no  Marcenaria App "),
            "codigo no marcenaria app"
        );
        assert_eq!(normalizar("Tem veio (sim/não)"), "tem veio");
        assert_eq!(normalizar("Peças por unidade"), "pecas por unidade");
        assert_eq!(normalizar("Dobradiça-caneco"), "dobradica caneco");
    }

    #[test]
    fn fita_que_so_herda_a_aparencia_da_chapa_deixa_a_celula_vazia() {
        let origem = || OrigemAcervo {
            id: "ambientcg/Wood049".into(),
            revisao: 1,
            licenca: "CC0-1.0".into(),
        };
        let aparencia_da_chapa = AparenciaMaterial {
            acervo: Some(origem()),
            ..AparenciaMaterial::default()
        };
        let material =
            |codigo: &str, tipo: TipoMaterial, aparencia: Option<AparenciaMaterial>| Material {
                nome: codigo.into(),
                codigo: codigo.into(),
                revisao: 1,
                codigos_externos: BTreeMap::new(),
                tipo,
                cor: None,
                textura: None,
                aparencia,
            };
        let chapa = material(
            "CARV",
            TipoMaterial::Chapa {
                espessura: Medida::de_mm(18.0).unwrap(),
                comprimento: Medida::de_mm(2750.0).unwrap(),
                largura: Medida::de_mm(1830.0).unwrap(),
                tem_veio: true,
                refilo: Medida::de_mm(0.0).unwrap(),
            },
            Some(aparencia_da_chapa.clone()),
        );
        let fita_herdada = material(
            "FITA-C",
            TipoMaterial::Fita {
                largura: Medida::de_mm(22.0).unwrap(),
                espessura: Medida::de_mm(1.0).unwrap(),
                combina_com: Some("CARV".into()),
            },
            Some(aparencia_da_chapa.clone()),
        );
        // A fita tem aparência própria (rugosidade diferente): a célula leva o id, para não herdar.
        let aparencia_propria = AparenciaMaterial {
            rugosidade: Some(0.2),
            ..aparencia_da_chapa.clone()
        };
        let fita_propria = material(
            "FITA-P",
            TipoMaterial::Fita {
                largura: Medida::de_mm(22.0).unwrap(),
                espessura: Medida::de_mm(1.0).unwrap(),
                combina_com: Some("CARV".into()),
            },
            Some(aparencia_propria.clone()),
        );
        let catalogo = CatalogoDaEmpresa {
            materiais: vec![chapa, fita_herdada.clone(), fita_propria.clone()],
            ..CatalogoDaEmpresa::default()
        };
        let com_chapa = |m: &Material| aparencia_celula_da_fita(&catalogo, m, Some("CARV"));
        assert_eq!(com_chapa(&fita_herdada), Celula::default());
        assert_eq!(com_chapa(&fita_propria), txt("ambientcg/Wood049"));
    }

    fn mm(texto: &str, e_texto: bool) -> Result<f64, String> {
        ler_mm(&Celula {
            valor: texto.into(),
            e_texto,
        })
    }

    #[test]
    fn medidas_em_texto_e_numero() {
        assert_eq!(mm("18", true), Ok(18.0));
        assert_eq!(mm("18,5", true), Ok(18.5));
        assert_eq!(mm("18.5", true), Ok(18.5));
        assert_eq!(mm("1.234,5", true), Ok(1234.5));
        assert_eq!(mm("2750 mm", true), Ok(2750.0));
        assert_eq!(mm("0.45", false), Ok(0.45));
        // Número do Excel com três casas não é ambíguo; texto é.
        assert_eq!(mm("2.750", false), Ok(2.75));
        assert!(mm("2.750", true).unwrap_err().contains("ambíguo"));
        assert!(mm("abc", true).is_err());
        assert!(mm("inf", true).is_err());
        assert!(mm("NaN", false).is_err());
    }

    #[test]
    fn sim_e_nao() {
        for s in ["sim", "Sim", "S", "1", "x", "verdadeiro"] {
            assert_eq!(ler_sim_nao(s), Some(true), "{s}");
        }
        for s in ["não", "Nao", "N", "0", "falso"] {
            assert_eq!(ler_sim_nao(s), Some(false), "{s}");
        }
        assert_eq!(ler_sim_nao("talvez"), None);
    }

    #[test]
    fn regra_com_medidas_por_cima_do_valor_inicial() {
        let r = regra_da_planilha(
            "Dobradiça caneco",
            Some("diametro_caneco=26; distancia_caneco_borda=22,5; sobreposicao=meia"),
        )
        .unwrap();
        let RegraFuracao::DobradicaCaneco(d) = r else {
            panic!("{r:?}")
        };
        assert_eq!(d.diametro_caneco, Medida::de_decimos(260));
        assert_eq!(d.distancia_caneco_borda, Medida::de_decimos(225));
        assert_eq!(d.sobreposicao, modelo::Sobreposicao::Meia);
        // O resto continua como o valor inicial.
        assert_eq!(
            d.profundidade_caneco,
            modelo::RegraDobradicaCaneco::default().profundidade_caneco
        );
    }

    #[test]
    fn regra_com_erro_diz_o_que_aceita() {
        let (c, m) = regra_da_planilha("minifix", Some("diametro=3")).unwrap_err();
        assert_eq!(c, 5);
        assert!(m.contains("diametro_tambor"), "{m}");
        let (c, m) = regra_da_planilha("minifix", Some("quantidade=3")).unwrap_err();
        assert_eq!(c, 5);
        assert!(m.contains("tabelas"), "{m}");
        let (c, m) = regra_da_planilha("parafuso", None).unwrap_err();
        assert_eq!(c, 4);
        assert!(m.contains("minifix"), "{m}");
        assert!(regra_da_planilha("puxador", Some("entre_furos")).is_err());
        assert!(regra_da_planilha("suporte_prateleira", Some("furos_acima=2,5")).is_err());
        assert!(regra_da_planilha("parafuso_montagem", Some("escareado=talvez")).is_err());
    }

    #[test]
    fn medidas_exportadas_so_o_que_difere() {
        let r = regra_da_planilha("puxador", Some("entre_furos=160")).unwrap();
        assert_eq!(medidas_da_regra(&r), ("entre_furos=160".to_owned(), true));
        assert_eq!(
            medidas_da_regra(&RegraFuracao::puxador()),
            (String::new(), true)
        );
        // Tabela diferente do valor inicial: a planilha não carrega.
        let mut json = serde_json::to_value(RegraFuracao::dobradica_caneco()).unwrap();
        json["quantidade"] = serde_json::json!([{ "ate": null, "quantidade": 2 }]);
        let r: RegraFuracao = serde_json::from_value(json).unwrap();
        assert!(!medidas_da_regra(&r).1);
    }
}
