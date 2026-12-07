//! Leitor de tabelas de penas `.ctb` do AutoCAD (estilos de plotagem por cor), em Rust puro.
//!
//! # O formato (como o leitor o entende)
//!
//! Um `.ctb` compactado é um **cabeçalho de 60 bytes** seguido de um fluxo **zlib**:
//!
//! - 48 bytes de texto ASCII: `PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec` (no `.stb`,
//!   `STBVER1` no lugar de `CTBVER1`);
//! - 12 bytes: três inteiros de 32 bits, little-endian: o Adler-32 do corpo compactado, o tamanho
//!   do texto descompactado (contando um byte NUL final) e o tamanho do corpo compactado.
//!
//! O texto descompactado (linhas, `{` e `}` abrindo e fechando blocos, `chave=valor`, strings
//! só com aspas de abertura) tem: `description`, `aci_table_available`, `scale_factor`,
//! `apply_factor`, `custom_lineweight_display_units`; o bloco `aci_table` (nomes); o bloco
//! `plot_style`, com um sub-bloco numerado de 0 a 254 por pena (a pena `n` é a cor ACI `n + 1`),
//! cada um com `name`, `localized_name`, `description`, `color`, `mode_color`, `color_policy`,
//! `physical_pen_number`, `virtual_pen_number`, `screen`, `linepattern_size`, `linetype`,
//! `adaptive_linetype`, `lineweight`, `fill_style`, `end_style` e `join_style`; e o bloco
//! `custom_lineweight_table` (`índice=mm`). O formato foi conferido na documentação do `ezdxf`
//! (módulo `acadctb`); nenhum código dele foi copiado. [CONFERIR com .ctb real do Felipe: tudo
//! aqui foi escrito pela documentação e testado com arquivos que o próprio teste grava; falta um
//! `.ctb` de verdade do AutoCAD dele.]
//!
//! # O que vira o quê
//!
//! - `color` e `mode_color`: o ezdxf (que o AutoCAD segue) diz que, numa cor de usuário, o
//!   **`mode_color` guarda o RGB verdadeiro** (tipo `0xC2`), enquanto o `color` pode vir como
//!   índice ACI (tipo `0xC3`, com um valor que **não** é o RGB). Por isso a regra é: `color` igual
//!   a `-1` ou `0xC3FFFFFF` é "cor do objeto" (e o `mode_color` nem é olhado, como no ezdxf);
//!   senão vale o `mode_color` se ele existe, é um inteiro de 32 bits e tem tipo conhecido, e só
//!   sem ele vale o `color`. Cada valor é lido assim: `0xC2RRGGBB` (RGB) vira
//!   [`CorDaPena::Fixa`]; `0xC3` com índice 1 a 255 vira a cor da paleta ACI (a mesma
//!   [`rgb_do_aci`]); `0xC3FFFFFF` e `-1` viram "do objeto"; `0xC0` e `0xC1` (por camada, por
//!   bloco) viram "do objeto". **Tipo desconhecido não recusa o arquivo**: se nenhum dos dois
//!   valores tem tipo conhecido, a pena fica "do objeto" e o relatório avisa a contagem. Quando
//!   o `mode_color` manda no lugar do `color` (os dois divergem), o relatório também avisa. Um
//!   `color` que nem cabe em 32 bits ou não é número continua sendo erro. [CONFERIR com .ctb
//!   real do Felipe: se o AutoCAD dele grava `color` em `0xC3` e `mode_color` em `0xC2`, e se a
//!   regra acima acerta a cor da pena.]
//! - `lineweight`: índice 0 é "espessura do objeto" ([`EspessuraDaPena::DoObjeto`]); outro índice
//!   é o valor (mm) da tabela `custom_lineweight_table`, vira [`EspessuraDaPena::Mm`]. Índice fora
//!   da tabela, ou tabela ausente quando alguma pena precisa dela, é erro.
//! - `screen`: de 0 a 100 vira a intensidade. Com `color_policy` sem o **bit 0** (valor 1,
//!   `DITHERING_ON` no ezdxf; o bit 1, valor 2, é `GRAYSCALE_ON`, tons de cinza) a retícula é
//!   ignorada, porque no AutoCAD ela depende do *dithering*, e a intensidade fica 100; isso entra
//!   no relatório. [CONFERIR: o efeito no AutoCAD; sem `color_policy` vale a retícula.]
//! - O que **não** é lido, e vai para [`RelatorioDaLeitura::ignorados`]: números de
//!   pena física e virtual, tipo de linha da pena, padrão de linha, preenchimento, **ponta e canto**
//!   (a saída é sempre redonda, [`super::PONTA_REDONDA`]), tons de cinza, `scale_factor`,
//!   `apply_factor`, a unidade de exibição das espessuras e os nomes da `aci_table`. As espessuras
//!   do arquivo são sempre em mm.
//! - Penas que o arquivo não tem (menos de 255) ficam [`Pena::DO_OBJETO`] (conta em
//!   `penas_ausentes`).
//!
//! # Hostilidade
//!
//! Nenhum arquivo faz o leitor entrar em pânico: toda falha é um [`ErroCtb`] tipado, com mensagem
//! em português. Limites: arquivo de até [`MAX_BYTES_DO_ARQUIVO`] (4 MiB), texto descompactado de
//! até [`MAX_TEXTO_DESCOMPRIMIDO`] (4 MiB; a descompressão para ao chegar nele, então uma "bomba"
//! não enche a memória), 50 000 linhas, 8 níveis de blocos e 5 000 blocos. O arquivo `.stb` (por
//! nome de estilo, não por cor) é recusado. O texto é lido como UTF-8; se não for UTF-8 válido
//! (o AutoCAD em português pode gravar em ANSI, Windows-1252), é decodificado como Windows-1252
//! (todo byte vira um caractere: `0x80..=0x9F` pela tabela própria, o resto como Latin-1) e a
//! leitura registra um **aviso** no relatório. Por isso o erro `TextoNaoUtf8` deixou de existir.
//! [CONFERIR com um `.ctb` real em português: um UTF-8 que por azar também seria válido como
//! Windows-1252 nunca é confundido (a leitura tenta UTF-8 primeiro), mas um arquivo em ANSI cujos
//! acentos formem, por acaso, uma sequência UTF-8 válida seria lido como UTF-8; é raro demais
//! para tratar.]
//!
//! Valores com **apêndice** (`0.0076200000000 (+7.Z+"8V?S_LC )`: um número, um espaço e lixo
//! entre parênteses, visto em arquivos reais; ezdxf, issue 1069) são lidos pelo que vem antes do
//! primeiro espaço, com aviso no relatório. Vale para qualquer valor que não começa com aspas e
//! termina em `)`. [CONFERIR com .ctb real: em que campo o AutoCAD grava isso.]
//!
//! Os tamanhos e o Adler-32 do cabeçalho só geram **aviso** no relatório quando não batem com o
//! corpo (o ezdxf também não os confere; o zlib já tem o seu próprio Adler-32, esse sim conferido).
//!
//! O gravador de `.ctb` existe **só nos testes**, para a ida e volta.

use std::collections::BTreeMap;
use std::fmt;

use crate::codificacao::decodificar_windows_1252;

use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_zlib_with_limit};

use super::{
    CorDaPena, ESPESSURA_MAXIMA_MM, ErroDaTabela, EspessuraDaPena, MAX_CARACTERES_DA_DESCRICAO,
    NUMERO_DE_PENAS, Pena, TabelaDePenas,
};
use crate::exibicao::rgb_do_aci;

/// Tamanho máximo do arquivo `.ctb`, em bytes.
pub const MAX_BYTES_DO_ARQUIVO: usize = 4 * 1024 * 1024;
/// Tamanho máximo do texto descompactado, em bytes.
pub const MAX_TEXTO_DESCOMPRIMIDO: usize = 4 * 1024 * 1024;

const PREFIXO_CTB: &[u8] = b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec";
const TAMANHO_DO_CABECALHO: usize = 60;
const MAX_LINHAS: usize = 50_000;
const MAX_PROFUNDIDADE: usize = 8;
const MAX_BLOCOS: usize = 5_000;
const MAX_ENTRADAS_DA_TABELA_DE_ESPESSURAS: usize = 1_000;

/// Por que um `.ctb` não foi lido.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ErroCtb {
    /// O arquivo passa do limite.
    ArquivoGrande { tamanho: usize, maximo: usize },
    /// O arquivo acaba antes do fim do cabeçalho ou do fluxo compactado.
    Truncado,
    /// Não começa com o cabeçalho de um `.ctb` compactado.
    CabecalhoInvalido,
    /// É um `.stb` (estilos por nome), que não é aceito.
    ArquivoStb,
    /// O fluxo zlib está corrompido.
    ZlibCorrompido { detalhe: String },
    /// O texto descompactado passa do limite (ou o cabeçalho declara que passa).
    TextoGrande { maximo: usize },
    /// Linha que não é `chave=valor`, nem abre nem fecha bloco (número da linha, de 1).
    LinhaInvalida { linha: usize },
    /// `{` sem `}` ou `}` sem `{`.
    ChavesDesbalanceadas { linha: usize },
    /// Blocos dentro de blocos demais.
    ProfundidadeExcessiva { maximo: usize },
    /// Linhas ou blocos demais.
    LimiteExcedido { o_que: &'static str, maximo: usize },
    /// O arquivo não tem o bloco `plot_style`.
    SemPenas,
    /// O nome de um sub-bloco de `plot_style` não é um número de 0 a 254.
    IndiceDePenaInvalido { nome: String },
    /// Dois sub-blocos com o mesmo número.
    PenaRepetida { indice: usize },
    /// Um campo com valor que não vale (texto não numérico, `NaN`, negativo, fora da faixa).
    ValorInvalido {
        /// A cor ACI da pena (de 1 a 255), ou 0 quando é da tabela de espessuras.
        aci: usize,
        campo: &'static str,
        valor: String,
    },
    /// Uma espessura da tabela (ou o índice dela) fora do permitido (0 a 25 mm).
    EspessuraInvalida { indice: usize, valor: String },
    /// A pena pede o índice de espessura `indice` e a tabela do arquivo tem `tamanho` entradas.
    IndiceDeEspessuraForaDaTabela {
        aci: usize,
        indice: usize,
        tamanho: usize,
    },
    /// Alguma pena usa uma espessura da tabela e o arquivo não tem a tabela.
    SemTabelaDeEspessuras,
    /// A tabela montada não passa na validação.
    TabelaInvalida(ErroDaTabela),
}

impl fmt::Display for ErroCtb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArquivoGrande { tamanho, maximo } => write!(
                f,
                "o arquivo .ctb tem {tamanho} bytes; o máximo aceito é {maximo}"
            ),
            Self::Truncado => write!(f, "o arquivo .ctb está incompleto (cortado)"),
            Self::CabecalhoInvalido => write!(
                f,
                "isto não é um arquivo .ctb compactado do AutoCAD (cabeçalho diferente)"
            ),
            Self::ArquivoStb => write!(
                f,
                "arquivos .stb (estilos de plotagem por nome) não são aceitos; use um .ctb (por cor)"
            ),
            Self::ZlibCorrompido { detalhe } => {
                write!(
                    f,
                    "o conteúdo compactado do .ctb está corrompido ({detalhe})"
                )
            }
            Self::TextoGrande { maximo } => write!(
                f,
                "o conteúdo do .ctb descompactado passa de {maximo} bytes; arquivo recusado"
            ),
            Self::LinhaInvalida { linha } => write!(f, "linha {linha} do .ctb não é reconhecida"),
            Self::ChavesDesbalanceadas { linha } => {
                write!(
                    f,
                    "chaves {{ }} desbalanceadas no .ctb (perto da linha {linha})"
                )
            }
            Self::ProfundidadeExcessiva { maximo } => {
                write!(f, "blocos do .ctb aninhados além de {maximo} níveis")
            }
            Self::LimiteExcedido { o_que, maximo } => {
                write!(f, "o .ctb tem {o_que} demais (máximo {maximo})")
            }
            Self::SemPenas => write!(f, "o .ctb não tem o bloco plot_style (as penas)"),
            Self::IndiceDePenaInvalido { nome } => write!(
                f,
                "pena \"{nome}\" do .ctb: o número precisa estar entre 0 e {}",
                NUMERO_DE_PENAS - 1
            ),
            Self::PenaRepetida { indice } => write!(f, "pena {indice} repetida no .ctb"),
            Self::ValorInvalido { aci, campo, valor } => {
                if *aci == 0 {
                    write!(f, "valor inválido em {campo}: \"{valor}\"")
                } else {
                    write!(f, "pena {aci}: valor inválido em {campo}: \"{valor}\"")
                }
            }
            Self::EspessuraInvalida { indice, valor } => write!(
                f,
                "tabela de espessuras do .ctb, entrada {indice}: \"{valor}\" fora de 0 a {ESPESSURA_MAXIMA_MM} mm"
            ),
            Self::IndiceDeEspessuraForaDaTabela {
                aci,
                indice,
                tamanho,
            } => write!(
                f,
                "pena {aci}: espessura de índice {indice}, mas a tabela do .ctb tem {tamanho} entradas"
            ),
            Self::SemTabelaDeEspessuras => write!(
                f,
                "o .ctb usa espessuras da tabela, mas não traz a tabela de espessuras"
            ),
            Self::TabelaInvalida(e) => write!(f, "tabela resultante inválida: {e}"),
        }
    }
}

impl std::error::Error for ErroCtb {}

/// O que a leitura fez com o que não coube na nossa tabela.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelatorioDaLeitura {
    /// Quantas penas o arquivo trazia.
    pub penas_lidas: usize,
    /// Quantas das 255 não vieram (ficam "do objeto").
    pub penas_ausentes: usize,
    /// O que o arquivo tem e a tabela não usa (uma frase por item, com a contagem).
    pub ignorados: Vec<String>,
    /// Coisas estranhas que não impediram a leitura (tamanhos do cabeçalho que não batem, ...).
    pub avisos: Vec<String>,
}

/// Uma tabela lida de um `.ctb` e o relatório da leitura.
#[derive(Clone, Debug, PartialEq)]
pub struct LeituraCtb {
    pub tabela: TabelaDePenas,
    pub relatorio: RelatorioDaLeitura,
}

/// Lê um `.ctb` compactado do AutoCAD e o converte numa [`TabelaDePenas`] de nome `nome`.
///
/// Nunca entra em pânico. A tabela devolvida já passou em [`TabelaDePenas::validar`] (por isso o
/// `nome` precisa ser um nome válido de tabela).
pub fn ler_ctb(bytes: &[u8], nome: &str) -> Result<LeituraCtb, ErroCtb> {
    let mut relatorio = RelatorioDaLeitura::default();
    let texto = descompactar(bytes, &mut relatorio)?;
    let raiz = analisar(&texto, &mut relatorio)?;
    converter(&raiz, nome, relatorio)
}

// ---------------------------------------------------------------------------------------
// Contêiner: cabeçalho de 60 bytes e zlib
// ---------------------------------------------------------------------------------------

fn adler32(dados: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for pedaco in dados.chunks(5552) {
        for &x in pedaco {
            a += u32::from(x);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

fn u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn descompactar(bytes: &[u8], relatorio: &mut RelatorioDaLeitura) -> Result<String, ErroCtb> {
    if bytes.len() > MAX_BYTES_DO_ARQUIVO {
        return Err(ErroCtb::ArquivoGrande {
            tamanho: bytes.len(),
            maximo: MAX_BYTES_DO_ARQUIVO,
        });
    }
    if !bytes.starts_with(b"PIAFILE") {
        // Um prefixo curto de "PIAFILE" ainda pode ser um arquivo cortado.
        return Err(if !bytes.is_empty() && b"PIAFILE".starts_with(bytes) {
            ErroCtb::Truncado
        } else {
            ErroCtb::CabecalhoInvalido
        });
    }
    if bytes.len() >= 26 && &bytes[18..26] == b",STBVER1" {
        return Err(ErroCtb::ArquivoStb);
    }
    if !bytes.starts_with(PREFIXO_CTB) {
        return Err(
            if bytes.len() < PREFIXO_CTB.len() && PREFIXO_CTB.starts_with(bytes) {
                ErroCtb::Truncado
            } else {
                ErroCtb::CabecalhoInvalido
            },
        );
    }
    if bytes.len() <= TAMANHO_DO_CABECALHO {
        return Err(ErroCtb::Truncado);
    }
    let adler = u32_le(&bytes[48..52]);
    let tamanho_texto = u32_le(&bytes[52..56]);
    let tamanho_corpo = u32_le(&bytes[56..60]);
    let corpo = &bytes[TAMANHO_DO_CABECALHO..];
    if tamanho_texto as usize > MAX_TEXTO_DESCOMPRIMIDO {
        return Err(ErroCtb::TextoGrande {
            maximo: MAX_TEXTO_DESCOMPRIMIDO,
        });
    }
    let mut dados =
        decompress_to_vec_zlib_with_limit(corpo, MAX_TEXTO_DESCOMPRIMIDO).map_err(|e| {
            match e.status {
                TINFLStatus::HasMoreOutput => ErroCtb::TextoGrande {
                    maximo: MAX_TEXTO_DESCOMPRIMIDO,
                },
                TINFLStatus::NeedsMoreInput => ErroCtb::Truncado,
                outro => ErroCtb::ZlibCorrompido {
                    detalhe: format!("{outro:?}"),
                },
            }
        })?;
    if tamanho_corpo as usize != corpo.len() {
        relatorio.avisos.push(format!(
            "o cabeçalho diz {tamanho_corpo} bytes compactados e o arquivo tem {}",
            corpo.len()
        ));
    }
    if adler != adler32(corpo) {
        relatorio
            .avisos
            .push("o Adler-32 do cabeçalho não confere com o corpo compactado".into());
    }
    if tamanho_texto as usize != dados.len() {
        relatorio.avisos.push(format!(
            "o cabeçalho diz {tamanho_texto} bytes descompactados e saíram {}",
            dados.len()
        ));
    }
    // O gravador do AutoCAD termina o texto com um byte NUL.
    while dados.last() == Some(&0) {
        dados.pop();
    }
    match String::from_utf8(dados) {
        Ok(texto) => Ok(texto),
        Err(e) => {
            relatorio.avisos.push(
                "o texto do .ctb não é UTF-8; foi lido como Windows-1252 (ANSI do Windows)".into(),
            );
            Ok(decodificar_windows_1252(e.as_bytes()))
        }
    }
}

// ---------------------------------------------------------------------------------------
// Texto: árvore de blocos
// ---------------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct No {
    nome: String,
    pares: Vec<(String, String)>,
    filhos: Vec<No>,
}

impl No {
    fn valor(&self, chave: &str) -> Option<&str> {
        self.pares
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(chave))
            .map(|(_, v)| v.as_str())
    }

    fn filho(&self, nome: &str) -> Option<&No> {
        self.filhos
            .iter()
            .find(|f| f.nome.eq_ignore_ascii_case(nome))
    }
}

/// O valor sem as aspas (o AutoCAD só grava a de abertura).
fn sem_aspas(v: &str) -> &str {
    v.trim().trim_start_matches('"').trim_end_matches('"')
}

/// Um valor no padrão `<número> (<lixo>)`: devolve só o que vem antes do primeiro espaço. Só vale
/// para valor que não é texto (não começa com aspas) e termina em `)`.
fn sem_apendice(valor: &str) -> Option<&str> {
    let v = valor.trim();
    if v.starts_with('"') || !v.ends_with(')') {
        return None;
    }
    v.find(' ').map(|i| &v[..i])
}

fn analisar(texto: &str, relatorio: &mut RelatorioDaLeitura) -> Result<No, ErroCtb> {
    let mut apendices = 0usize;
    let mut pilha: Vec<No> = vec![No::default()];
    let mut blocos = 0usize;
    let mut linhas = 0usize;
    for (i, bruta) in texto.lines().enumerate() {
        let numero = i + 1;
        linhas += 1;
        if linhas > MAX_LINHAS {
            return Err(ErroCtb::LimiteExcedido {
                o_que: "linhas",
                maximo: MAX_LINHAS,
            });
        }
        let linha = bruta.trim();
        if linha.is_empty() {
            continue;
        }
        if linha == "}" {
            if pilha.len() < 2 {
                return Err(ErroCtb::ChavesDesbalanceadas { linha: numero });
            }
            let fechado = pilha.pop().unwrap_or_default();
            if let Some(pai) = pilha.last_mut() {
                pai.filhos.push(fechado);
            }
        } else if let Some(pos) = linha.find('=') {
            let chave = linha[..pos].trim();
            if chave.is_empty() || chave.contains(['{', '}']) {
                return Err(ErroCtb::LinhaInvalida { linha: numero });
            }
            if let Some(atual) = pilha.last_mut() {
                let valor = &linha[pos + 1..];
                let valor = match sem_apendice(valor) {
                    Some(limpo) => {
                        apendices += 1;
                        limpo
                    }
                    None => valor,
                };
                atual.pares.push((chave.to_owned(), valor.to_owned()));
            }
        } else if let Some(nome) = linha.strip_suffix('{') {
            let nome = nome.trim();
            if nome.is_empty() || nome.contains(['{', '}']) {
                return Err(ErroCtb::LinhaInvalida { linha: numero });
            }
            blocos += 1;
            if blocos > MAX_BLOCOS {
                return Err(ErroCtb::LimiteExcedido {
                    o_que: "blocos",
                    maximo: MAX_BLOCOS,
                });
            }
            if pilha.len() > MAX_PROFUNDIDADE {
                return Err(ErroCtb::ProfundidadeExcessiva {
                    maximo: MAX_PROFUNDIDADE,
                });
            }
            pilha.push(No {
                nome: nome.to_owned(),
                ..No::default()
            });
        } else {
            return Err(ErroCtb::LinhaInvalida { linha: numero });
        }
    }
    if pilha.len() != 1 {
        return Err(ErroCtb::ChavesDesbalanceadas {
            linha: texto.lines().count(),
        });
    }
    if apendices > 0 {
        relatorio.avisos.push(format!(
            "{apendices} valor(es) com apêndice entre parênteses (padrão visto em arquivos do \
             AutoCAD): lidos só pelo que vem antes do primeiro espaço"
        ));
    }
    Ok(pilha.pop().unwrap_or_default())
}

// ---------------------------------------------------------------------------------------
// Conversão para a nossa tabela
// ---------------------------------------------------------------------------------------

fn cortar(v: &str) -> String {
    v.chars().take(40).collect()
}

fn inteiro(no: &No, aci: usize, campo: &'static str) -> Result<Option<i64>, ErroCtb> {
    match no.valor(campo) {
        None => Ok(None),
        Some(v) => {
            let v = sem_aspas(v);
            v.parse::<i64>()
                .map(Some)
                .map_err(|_| ErroCtb::ValorInvalido {
                    aci,
                    campo,
                    valor: cortar(v),
                })
        }
    }
}

/// Inteiro de um campo que o leitor só ignora: o que não é número conta como ausente.
fn inteiro_ignorado(no: &No, campo: &str) -> Option<i64> {
    no.valor(campo).and_then(|v| sem_aspas(v).parse().ok())
}

/// O que um valor de cor de 32 bits diz (`color` ou `mode_color`), antes de virar [`CorDaPena`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum CorLida {
    Objeto,
    Rgb(u32),
    Aci(u32),
    PorCamadaOuBloco,
    TipoDesconhecido,
}

/// Lê o valor de 32 bits (com ou sem sinal) de um campo de cor. `None`: não cabe em 32 bits.
fn decodificar_cor(v: i64) -> Option<CorLida> {
    // O arquivo grava 32 bits com sinal; aceita também o valor sem sinal.
    if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&v) {
        return None;
    }
    let u = (v & 0xFFFF_FFFF) as u32;
    let baixo = u & 0xFF_FFFF;
    Some(match u >> 24 {
        0xC2 => CorLida::Rgb(baixo),
        0xC3 if baixo == 0xFF_FFFF => CorLida::Objeto,
        0xC3 if (1..=255).contains(&baixo) => CorLida::Aci(baixo),
        0xC3 => CorLida::Objeto,
        0xC0 | 0xC1 => CorLida::PorCamadaOuBloco,
        // -1 (0xFFFFFFFF) também é "cor do objeto".
        0xFF if baixo == 0xFF_FFFF => CorLida::Objeto,
        _ => CorLida::TipoDesconhecido,
    })
}

/// A cor da pena, pela regra do `ezdxf` (ver a doc do módulo): `color` "do objeto" manda; senão
/// vale o `mode_color` (o RGB verdadeiro, quando o `color` vem como ACI `0xC3`) se ele é um
/// inteiro de 32 bits de tipo conhecido; senão, o `color`. Tipo desconhecido nos dois deixa a pena
/// "do objeto", com aviso (não recusa o arquivo).
fn cor_da_pena(no: &No, aci: usize, contagem: &mut Contagem) -> Result<CorDaPena, ErroCtb> {
    let Some(v) = inteiro(no, aci, "color")? else {
        return Ok(CorDaPena::DoObjeto);
    };
    let Some(da_cor) = decodificar_cor(v) else {
        return Err(ErroCtb::ValorInvalido {
            aci,
            campo: "color",
            valor: v.to_string(),
        });
    };
    // "Cor do objeto" no `color`: o ezdxf nem lê o `mode_color`.
    let escolhida = if da_cor == CorLida::Objeto {
        da_cor
    } else {
        let do_modo = no.valor("mode_color").map(|m| {
            let lido = sem_aspas(m).parse::<i64>().ok().and_then(decodificar_cor);
            if lido.is_none() {
                contagem.modo_ilegivel += 1;
            }
            lido
        });
        match do_modo.flatten() {
            Some(m) if m != CorLida::TipoDesconhecido => {
                if m != da_cor {
                    contagem.modo_no_lugar_do_color += 1;
                }
                m
            }
            _ => da_cor,
        }
    };
    Ok(match escolhida {
        CorLida::Objeto => CorDaPena::DoObjeto,
        CorLida::Rgb(rgb) => CorDaPena::Fixa(rgb),
        CorLida::Aci(i) => {
            contagem.cor_aci_fixa += 1;
            CorDaPena::Fixa(rgb_do_aci(i as i32))
        }
        CorLida::PorCamadaOuBloco => {
            contagem.cor_por_camada_ou_bloco += 1;
            CorDaPena::DoObjeto
        }
        CorLida::TipoDesconhecido => {
            contagem.cor_de_tipo_desconhecido += 1;
            CorDaPena::DoObjeto
        }
    })
}

#[derive(Default)]
struct Contagem {
    cor_aci_fixa: usize,
    cor_por_camada_ou_bloco: usize,
    reticula_desligada: usize,
    ponta_ou_canto: usize,
    tipo_de_linha: usize,
    preenchimento: usize,
    cinza: usize,
    modo_no_lugar_do_color: usize,
    modo_ilegivel: usize,
    cor_de_tipo_desconhecido: usize,
    penas_fisicas: usize,
}

/// A tabela `custom_lineweight_table` (ou `lineweight`): índice para mm.
fn tabela_de_espessuras(raiz: &No) -> Result<Option<Vec<Option<f64>>>, ErroCtb> {
    let Some(bloco) = raiz
        .filho("custom_lineweight_table")
        .or_else(|| raiz.filho("lineweight"))
    else {
        return Ok(None);
    };
    let mut mapa: BTreeMap<usize, f64> = BTreeMap::new();
    for (k, v) in &bloco.pares {
        let indice = k
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&i| i < MAX_ENTRADAS_DA_TABELA_DE_ESPESSURAS)
            .ok_or_else(|| ErroCtb::ValorInvalido {
                aci: 0,
                campo: "índice da tabela de espessuras",
                valor: cortar(k),
            })?;
        let texto = sem_aspas(v);
        let mm = texto
            .parse::<f64>()
            .ok()
            .filter(|m| m.is_finite() && (0.0..=ESPESSURA_MAXIMA_MM).contains(m))
            .ok_or_else(|| ErroCtb::EspessuraInvalida {
                indice,
                valor: cortar(texto),
            })?;
        mapa.insert(indice, mm);
    }
    let tamanho = mapa.keys().next_back().map_or(0, |m| m + 1);
    let mut tabela = vec![None; tamanho];
    for (i, mm) in mapa {
        tabela[i] = Some(mm);
    }
    Ok(Some(tabela))
}

fn converter(raiz: &No, nome: &str, mut rel: RelatorioDaLeitura) -> Result<LeituraCtb, ErroCtb> {
    let estilos = raiz.filho("plot_style").ok_or(ErroCtb::SemPenas)?;
    let espessuras = tabela_de_espessuras(raiz)?;
    let mut penas = vec![Pena::DO_OBJETO; NUMERO_DE_PENAS];
    let mut vistas = vec![false; NUMERO_DE_PENAS];
    let mut c = Contagem::default();
    for estilo in &estilos.filhos {
        let indice = estilo
            .nome
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&i| i < NUMERO_DE_PENAS)
            .ok_or_else(|| ErroCtb::IndiceDePenaInvalido {
                nome: cortar(&estilo.nome),
            })?;
        if vistas[indice] {
            return Err(ErroCtb::PenaRepetida { indice });
        }
        vistas[indice] = true;
        let aci = indice + 1;

        let cor = cor_da_pena(estilo, aci, &mut c)?;

        let espessura = match inteiro(estilo, aci, "lineweight")? {
            None | Some(0) => EspessuraDaPena::DoObjeto,
            Some(i) => {
                let i = usize::try_from(i).map_err(|_| ErroCtb::ValorInvalido {
                    aci,
                    campo: "lineweight",
                    valor: i.to_string(),
                })?;
                let tabela = espessuras.as_ref().ok_or(ErroCtb::SemTabelaDeEspessuras)?;
                match tabela.get(i).copied().flatten() {
                    Some(mm) => EspessuraDaPena::Mm(mm),
                    None => {
                        return Err(ErroCtb::IndiceDeEspessuraForaDaTabela {
                            aci,
                            indice: i,
                            tamanho: tabela.len(),
                        });
                    }
                }
            }
        };

        let tela = match inteiro(estilo, aci, "screen")? {
            None => 100,
            Some(s) if (0..=100).contains(&s) => s as u8,
            Some(s) => {
                return Err(ErroCtb::ValorInvalido {
                    aci,
                    campo: "screen",
                    valor: s.to_string(),
                });
            }
        };
        let politica = inteiro_ignorado(estilo, "color_policy");
        let intensidade = if politica.is_some_and(|p| p & 1 == 0) && tela < 100 {
            c.reticula_desligada += 1;
            100
        } else {
            tela
        };
        if politica.is_some_and(|p| p & 2 != 0) {
            c.cinza += 1;
        }

        if inteiro_ignorado(estilo, "end_style").is_some_and(|v| v != 4)
            || inteiro_ignorado(estilo, "join_style").is_some_and(|v| v != 5)
        {
            c.ponta_ou_canto += 1;
        }
        if inteiro_ignorado(estilo, "linetype").is_some_and(|v| v != 31) {
            c.tipo_de_linha += 1;
        }
        if inteiro_ignorado(estilo, "fill_style").is_some_and(|v| v != 73) {
            c.preenchimento += 1;
        }
        if inteiro_ignorado(estilo, "physical_pen_number").is_some_and(|v| v != 0)
            || inteiro_ignorado(estilo, "virtual_pen_number").is_some_and(|v| v != 0)
        {
            c.penas_fisicas += 1;
        }

        penas[indice] = Pena {
            cor,
            espessura,
            intensidade,
        };
    }
    rel.penas_lidas = vistas.iter().filter(|&&v| v).count();
    rel.penas_ausentes = NUMERO_DE_PENAS - rel.penas_lidas;
    registrar_ignorados(raiz, &c, &mut rel);

    let descricao: String = raiz
        .valor("description")
        .map(sem_aspas)
        .unwrap_or_default()
        .chars()
        .take(MAX_CARACTERES_DA_DESCRICAO)
        .collect();
    let tabela = TabelaDePenas {
        nome: nome.to_owned(),
        descricao,
        penas,
    };
    tabela.validar().map_err(ErroCtb::TabelaInvalida)?;
    Ok(LeituraCtb {
        tabela,
        relatorio: rel,
    })
}

fn registrar_ignorados(raiz: &No, c: &Contagem, rel: &mut RelatorioDaLeitura) {
    let mut ign = |n: usize, texto: &str| {
        if n > 0 {
            rel.ignorados.push(format!("{n} penas: {texto}"));
        }
    };
    ign(
        c.ponta_ou_canto,
        "ponta e canto próprios (a saída é sempre redonda)",
    );
    ign(c.tipo_de_linha, "tipo de linha da pena");
    ign(c.preenchimento, "estilo de preenchimento");
    ign(c.cinza, "tons de cinza");
    ign(c.penas_fisicas, "número de pena física ou virtual");
    ign(
        c.reticula_desligada,
        "retícula (screen) com a retícula desligada no arquivo; vale 100 %",
    );
    ign(
        c.cor_aci_fixa,
        "cor de índice ACI fixo, convertida pela paleta padrão",
    );
    ign(
        c.cor_por_camada_ou_bloco,
        "cor por camada ou por bloco, lida como cor do objeto",
    );
    let mut aviso = |n: usize, texto: &str| {
        if n > 0 {
            rel.avisos.push(format!("{n} penas: {texto}"));
        }
    };
    aviso(
        c.modo_no_lugar_do_color,
        "o mode_color (RGB verdadeiro) valeu no lugar do color, que diverge dele",
    );
    aviso(
        c.modo_ilegivel,
        "mode_color ilegível (não é número de 32 bits): valeu o color",
    );
    aviso(
        c.cor_de_tipo_desconhecido,
        "tipo de cor desconhecido no color e no mode_color: a pena ficou com a cor do objeto",
    );
    for chave in ["scale_factor", "apply_factor"] {
        if let Some(v) = raiz.valor(chave) {
            rel.ignorados.push(format!(
                "{chave}={} (escala de tipos de linha e preenchimentos)",
                sem_aspas(v)
            ));
        }
    }
    if raiz
        .valor("custom_lineweight_display_units")
        .is_some_and(|v| sem_aspas(v) != "0")
    {
        rel.ignorados.push(
            "custom_lineweight_display_units (só muda a unidade mostrada no editor do AutoCAD; as espessuras são em mm)"
                .into(),
        );
    }
    if raiz.filho("aci_table").is_some() {
        rel.ignorados.push("nomes da aci_table".into());
    }
}

// ---------------------------------------------------------------------------------------
// Testes (o gravador de .ctb só existe aqui)
// ---------------------------------------------------------------------------------------

#[cfg(test)]
mod testes {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec_zlib;
    use proptest::prelude::*;

    /// Empacota texto no contêiner `.ctb` compactado.
    fn empacotar(texto: &str) -> Vec<u8> {
        empacotar_com(PREFIXO_CTB, texto.as_bytes())
    }

    fn empacotar_com(prefixo: &[u8], texto: &[u8]) -> Vec<u8> {
        let mut com_nul = texto.to_vec();
        com_nul.push(0);
        let corpo = compress_to_vec_zlib(&com_nul, 6);
        let mut saida = prefixo.to_vec();
        saida.extend_from_slice(&adler32(&corpo).to_le_bytes());
        saida.extend_from_slice(&(com_nul.len() as u32).to_le_bytes());
        saida.extend_from_slice(&(corpo.len() as u32).to_le_bytes());
        saida.extend_from_slice(&corpo);
        saida
    }

    /// O texto de um `.ctb` com as penas dadas (índice, linhas do sub-bloco) e a tabela de
    /// espessuras dada.
    fn texto_com(penas: &[(usize, String)], espessuras: &[&str]) -> String {
        let mut t = String::from(
            "description=\"Teste\naci_table_available=TRUE\nscale_factor=1.000000\napply_factor=FALSE\ncustom_lineweight_display_units=0\n",
        );
        t.push_str("plot_style{\n");
        for (i, corpo) in penas {
            t.push_str(&format!("{i}{{\n{corpo}\n}}\n"));
        }
        t.push_str("}\ncustom_lineweight_table{\n");
        for (i, e) in espessuras.iter().enumerate() {
            t.push_str(&format!("{i}={e}\n"));
        }
        t.push_str("}\n");
        t
    }

    fn pena_txt(color: &str, lineweight: &str, screen: &str) -> String {
        format!(
            "name=\"Color_1\nlocalized_name=\"Color_1\ndescription=\"\ncolor={color}\nmode_color={color}\ncolor_policy=1\nphysical_pen_number=0\nvirtual_pen_number=0\nscreen={screen}\nlinepattern_size=0.500000\nlinetype=31\nadaptive_linetype=TRUE\nlineweight={lineweight}\nfill_style=73\nend_style=4\njoin_style=5"
        )
    }

    /// Grava uma tabela como `.ctb` (só as penas que o formato representa: cor do objeto ou fixa,
    /// espessura do objeto ou fixa).
    fn gravar_ctb(t: &TabelaDePenas) -> Vec<u8> {
        let mut espessuras: Vec<f64> = vec![0.0];
        let mut penas = Vec::new();
        for (i, p) in t.penas.iter().enumerate() {
            let cor = match p.cor {
                CorDaPena::DoObjeto => -1_006_632_961i64,
                CorDaPena::Fixa(v) => i64::from((0xC200_0000u32 | v) as i32),
            };
            let lw = match p.espessura {
                EspessuraDaPena::DoObjeto => 0,
                EspessuraDaPena::Mm(v) => match espessuras.iter().position(|&e| e == v) {
                    Some(k) => k,
                    None => {
                        espessuras.push(v);
                        espessuras.len() - 1
                    }
                },
                EspessuraDaPena::DoObjetoNaSerieAbnt => panic!("não existe no .ctb"),
            };
            penas.push((
                i,
                pena_txt(
                    &cor.to_string(),
                    &lw.to_string(),
                    &p.intensidade.to_string(),
                ),
            ));
        }
        let tabela: Vec<String> = espessuras.iter().map(|e| format!("{e}")).collect();
        let refs: Vec<&str> = tabela.iter().map(String::as_str).collect();
        let mut texto = texto_com(&penas, &refs);
        texto = texto.replacen(
            "description=\"Teste",
            &format!("description=\"{}", t.descricao),
            1,
        );
        empacotar(&texto)
    }

    fn tabela_variada() -> TabelaDePenas {
        let mut t = TabelaDePenas::uniforme("Variada", "Minha descrição", Pena::DO_OBJETO);
        for (i, p) in t.penas.iter_mut().enumerate() {
            p.cor = match i % 3 {
                0 => CorDaPena::DoObjeto,
                1 => CorDaPena::PRETO,
                _ => CorDaPena::Fixa(0x10_2030 + i as u32),
            };
            p.espessura = match i % 4 {
                0 => EspessuraDaPena::DoObjeto,
                1 => EspessuraDaPena::Mm(0.13),
                2 => EspessuraDaPena::Mm(0.5),
                _ => EspessuraDaPena::Mm(1.4),
            };
            p.intensidade = (i % 101) as u8;
        }
        t
    }

    #[test]
    fn ida_e_volta_das_255_penas() {
        let t = tabela_variada();
        let bytes = gravar_ctb(&t);
        let lida = ler_ctb(&bytes, "Variada").expect("lê");
        assert_eq!(lida.tabela, t);
        assert_eq!(lida.relatorio.penas_lidas, 255);
        assert_eq!(lida.relatorio.penas_ausentes, 0);
        assert!(lida.relatorio.avisos.is_empty(), "{:?}", lida.relatorio);
    }

    #[test]
    fn cabecalho_tem_60_bytes_e_o_adler_confere() {
        let bytes = empacotar(&texto_com(&[], &["0.0"]));
        assert_eq!(&bytes[..48], PREFIXO_CTB);
        assert_eq!(PREFIXO_CTB.len(), 48);
        let corpo = &bytes[60..];
        assert_eq!(u32_le(&bytes[48..52]), adler32(corpo));
        assert_eq!(u32_le(&bytes[56..60]) as usize, corpo.len());
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn le_texto_no_estilo_do_autocad() {
        // Aspas só na abertura, indentação, CRLF, cores de vários tipos, retícula, ponta própria.
        let texto = "description=\"Tabela do escritório\r\naci_table_available=TRUE\r\nscale_factor=1.000000\r\napply_factor=FALSE\r\ncustom_lineweight_display_units=0\r\naci_table{\r\n  0=\"Color_1\r\n  1=\"Color_2\r\n}\r\nplot_style{\r\n  0{\r\n    name=\"Color_1\r\n    color=-1006632961\r\n    color_policy=1\r\n    screen=100\r\n    lineweight=0\r\n    end_style=4\r\n    join_style=5\r\n  }\r\n  1{\r\n    name=\"Color_2\r\n    color=-1040187392\r\n    mode_color=-1040187392\r\n    color_policy=1\r\n    screen=50\r\n    lineweight=3\r\n    end_style=0\r\n    join_style=0\r\n    fill_style=64\r\n  }\r\n  6{\r\n    color=-1023410177\r\n    lineweight=2\r\n    screen=100\r\n  }\r\n}\r\ncustom_lineweight_table{\r\n  0=0.000000\r\n  1=0.050000\r\n  2=0.090000\r\n  3=0.100000\r\n}\r\n";
        let l = ler_ctb(&empacotar(texto), "Escritório").expect("lê");
        let t = &l.tabela;
        assert_eq!(t.descricao, "Tabela do escritório");
        assert_eq!(t.penas[0], Pena::DO_OBJETO);
        assert_eq!(
            t.penas[1],
            Pena {
                cor: CorDaPena::Fixa(0x000000),
                espessura: EspessuraDaPena::Mm(0.10),
                intensidade: 50
            }
        );
        assert_eq!(t.penas[6].cor, CorDaPena::Fixa(0xFF_FFFF));
        assert_eq!(t.penas[6].espessura, EspessuraDaPena::Mm(0.09));
        assert_eq!(t.penas[2], Pena::DO_OBJETO);
        assert_eq!(l.relatorio.penas_lidas, 3);
        assert_eq!(l.relatorio.penas_ausentes, 252);
        let ign = l.relatorio.ignorados.join("\n");
        assert!(ign.contains("ponta e canto"), "{ign}");
        assert!(ign.contains("preenchimento"), "{ign}");
        assert!(ign.contains("scale_factor"), "{ign}");
        assert!(ign.contains("aci_table"), "{ign}");
    }

    #[test]
    fn reticula_desligada_vale_cem_e_entra_no_relatorio() {
        let corpo = pena_txt("-1006632961", "0", "40").replace("color_policy=1", "color_policy=0");
        let l = ler_ctb(&empacotar(&texto_com(&[(0, corpo)], &["0.0"])), "T").unwrap();
        assert_eq!(l.tabela.penas[0].intensidade, 100);
        assert!(l.relatorio.ignorados.iter().any(|s| s.contains("retícula")));
    }

    /// Uma pena (índice 0) com `color`, `mode_color` (ou nenhum) e `color_policy` dados.
    fn pena_com_modo(color: &str, mode_color: Option<&str>, politica: &str) -> String {
        let base = pena_txt(color, "0", "100")
            .replace("color_policy=1", &format!("color_policy={politica}"));
        match mode_color {
            Some(m) => base.replace(&format!("mode_color={color}"), &format!("mode_color={m}")),
            None => base.replace(&format!("mode_color={color}\n"), ""),
        }
    }

    fn ler_pena(color: &str, mode_color: Option<&str>) -> LeituraCtb {
        let t = texto_com(&[(0, pena_com_modo(color, mode_color, "1"))], &["0.0"]);
        ler_ctb(&empacotar(&t), "T").unwrap()
    }

    #[test]
    fn mode_color_e_o_rgb_real_quando_o_color_vem_como_aci() {
        // [I2 da revisão do PR 46] `color` 0xC30000FA (ACI 250, não é RGB) e `mode_color` 0xC2FF8000:
        // a cor é a laranja do `mode_color`, e o relatório avisa que ele mandou.
        let color = i64::from(0xC300_00FAu32 as i32).to_string();
        let modo = i64::from(0xC2FF_8000u32 as i32).to_string();
        let l = ler_pena(&color, Some(&modo));
        assert_eq!(l.tabela.penas[0].cor, CorDaPena::Fixa(0xFF8000));
        let avisos = l.relatorio.avisos.join("\n");
        assert!(
            avisos.contains("mode_color") && avisos.contains("no lugar do color"),
            "{avisos}"
        );
        assert!(
            !l.relatorio
                .ignorados
                .iter()
                .any(|i| i.contains("mode_color"))
        );
        // O ACI fixo do `color` não foi usado: não entra na contagem de "ACI convertido".
        assert!(!l.relatorio.ignorados.iter().any(|i| i.contains("ACI")));
    }

    #[test]
    fn mode_color_igual_ao_color_ausente_ou_ruim_nao_muda_nada() {
        let c2 = i64::from(0xC2FF_8000u32 as i32).to_string();
        // Iguais: sem aviso.
        let l = ler_pena(&c2, Some(&c2));
        assert_eq!(l.tabela.penas[0].cor, CorDaPena::Fixa(0xFF8000));
        assert!(l.relatorio.avisos.is_empty(), "{:?}", l.relatorio);
        // Sem `mode_color`: vale o `color`.
        let l = ler_pena(&c2, None);
        assert_eq!(l.tabela.penas[0].cor, CorDaPena::Fixa(0xFF8000));
        assert!(l.relatorio.avisos.is_empty());
        // `mode_color` ilegível (texto, fora de 32 bits) ou de tipo desconhecido: vale o `color`.
        for ruim in ["abc", "99999999999", "305419896"] {
            let l = ler_pena(&c2, Some(ruim));
            assert_eq!(l.tabela.penas[0].cor, CorDaPena::Fixa(0xFF8000), "{ruim}");
        }
        let l = ler_pena(&c2, Some("abc"));
        assert!(l.relatorio.avisos.join("\n").contains("ilegível"));
        // `color` "do objeto": o `mode_color` nem é olhado.
        let l = ler_pena("-1006632961", Some(&c2));
        assert_eq!(l.tabela.penas[0].cor, CorDaPena::DoObjeto);
        assert!(l.relatorio.avisos.is_empty());
    }

    #[test]
    fn tipo_de_cor_desconhecido_nao_recusa_o_arquivo() {
        // [M5] 0xFF000000 e 0x12345678: a pena cai em "cor do objeto" e o relatório avisa; as outras
        // penas do arquivo são lidas.
        let linhas = vec![
            (0, pena_txt("-16777216", "0", "100")),
            (1, pena_txt("305419896", "0", "100")),
            (
                2,
                pena_txt(&i64::from(0xC2FF_8000u32 as i32).to_string(), "0", "100"),
            ),
        ];
        let l = ler_ctb(&empacotar(&texto_com(&linhas, &["0.0"])), "T").expect("lê");
        assert_eq!(l.tabela.penas[0].cor, CorDaPena::DoObjeto);
        assert_eq!(l.tabela.penas[1].cor, CorDaPena::DoObjeto);
        assert_eq!(l.tabela.penas[2].cor, CorDaPena::Fixa(0xFF8000));
        let avisos = l.relatorio.avisos.join("\n");
        assert!(
            avisos.contains("2 penas") && avisos.contains("tipo de cor desconhecido"),
            "{avisos}"
        );
        // Com o `mode_color` de tipo conhecido, ele resolve a pena.
        let modo = i64::from(0xC2FF_8000u32 as i32).to_string();
        let l = ler_pena("-16777216", Some(&modo));
        assert_eq!(l.tabela.penas[0].cor, CorDaPena::Fixa(0xFF8000));
    }

    #[test]
    fn valor_com_apendice_e_lido_com_aviso() {
        // [M6] `0.0076200000000 (+7.Z+"8V?S_LC )` (ezdxf, issue 1069) na tabela de espessuras e em
        // campos inteiros.
        let apendice = "(+7.Z+\"8V?S_LC )";
        let corpo = pena_txt("-1", "1", "50")
            .replace("screen=50", &format!("screen=50 {apendice}"))
            .replace("lineweight=1", &format!("lineweight=1 {apendice}"));
        let t = texto_com(
            &[(0, corpo)],
            &["0.0", &format!("0.0076200000000 {apendice}")],
        );
        let l = ler_ctb(&empacotar(&t), "T").expect("lê");
        assert_eq!(l.tabela.penas[0].espessura, EspessuraDaPena::Mm(0.00762));
        assert_eq!(l.tabela.penas[0].intensidade, 50);
        let avisos = l.relatorio.avisos.join("\n");
        assert!(avisos.contains("3 valor(es) com apêndice"), "{avisos}");
        // Texto entre aspas que termina em `)` não é apêndice.
        let t = texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]).replace(
            "description=\"Teste",
            "description=\"Teste (com parênteses)",
        );
        let l = ler_ctb(&empacotar(&t), "T").unwrap();
        assert_eq!(l.tabela.descricao, "Teste (com parênteses)");
        assert!(l.relatorio.avisos.is_empty());
        // Lixo que continua não sendo número depois do corte continua sendo erro.
        let t = texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0", "abc (x)"]);
        assert!(matches!(
            ler_ctb(&empacotar(&t), "T").unwrap_err(),
            ErroCtb::EspessuraInvalida { indice: 1, .. }
        ));
    }

    #[test]
    fn so_o_bit_0_do_color_policy_liga_a_reticula() {
        // `DITHERING_ON` = 1 (bit 0); `GRAYSCALE_ON` = 2 (bit 1) não tem a ver com a retícula.
        for (politica, vale) in [("0", false), ("1", true), ("2", false), ("3", true)] {
            let corpo =
                pena_com_modo("-1006632961", None, politica).replace("screen=100", "screen=40");
            let l = ler_ctb(&empacotar(&texto_com(&[(0, corpo)], &["0.0"])), "T").unwrap();
            let esperado = if vale { 40 } else { 100 };
            assert_eq!(
                l.tabela.penas[0].intensidade, esperado,
                "color_policy={politica}"
            );
        }
    }

    #[test]
    fn cores_de_varios_tipos() {
        // 0xC2RRGGBB e 0xC3 com índice; também o valor sem sinal (0xC1FFFFFF: por bloco).
        let c2 = i64::from(0xC2FF_8000u32 as i32).to_string();
        let c3 = i64::from(0xC300_0001u32 as i32).to_string();
        let sem_sinal = 0xC200_00FFu32.to_string();
        let por_bloco = 0xC1FF_FFFFu32.to_string();
        let linhas = vec![
            (0, pena_txt("-1", "0", "100")),
            (1, pena_txt("-1006632961", "0", "100")),
            (2, pena_txt(&por_bloco, "0", "100")),
            (3, pena_txt(&c2, "0", "100")),
            (4, pena_txt(&c3, "0", "100")),
            (5, pena_txt(&sem_sinal, "0", "100")),
        ];
        let l = ler_ctb(&empacotar(&texto_com(&linhas, &["0.0"])), "T").unwrap();
        let p = &l.tabela.penas;
        assert_eq!(p[0].cor, CorDaPena::DoObjeto);
        assert_eq!(p[1].cor, CorDaPena::DoObjeto);
        assert_eq!(p[2].cor, CorDaPena::DoObjeto);
        assert_eq!(p[3].cor, CorDaPena::Fixa(0xFF8000));
        assert_eq!(p[4].cor, CorDaPena::Fixa(0xFF0000)); // ACI 1
        assert_eq!(p[5].cor, CorDaPena::Fixa(0x0000FF));
    }

    #[test]
    fn stb_e_recusado_com_erro_claro() {
        let stb = empacotar_com(
            b"PIAFILEVERSION_2.0,STBVER1,compress\r\npmzlibcodec",
            texto_com(&[], &["0.0"]).as_bytes(),
        );
        let e = ler_ctb(&stb, "T").unwrap_err();
        assert_eq!(e, ErroCtb::ArquivoStb);
        assert!(e.to_string().contains(".stb"));
    }

    #[test]
    fn cabecalho_falso_e_entradas_pequenas() {
        for lixo in [
            &b""[..],
            b"x",
            b"description=\"texto puro\"\n",
            b"PK\x03\x04 isto e um zip",
            b"PIAFILEVERSION_9.9,CTBVER1,compress\r\npmzlibcodec0123456789012",
            b"PIAFILEVERSION_2.0,CTBVER1,plain\r\npmzlibcodec",
        ] {
            let e = ler_ctb(lixo, "T").unwrap_err();
            assert!(
                matches!(e, ErroCtb::CabecalhoInvalido | ErroCtb::Truncado),
                "{lixo:?}: {e:?}"
            );
        }
        assert_eq!(ler_ctb(b"", "T").unwrap_err(), ErroCtb::CabecalhoInvalido);
        assert_eq!(ler_ctb(b"PIA", "T").unwrap_err(), ErroCtb::Truncado);
        assert_eq!(ler_ctb(PREFIXO_CTB, "T").unwrap_err(), ErroCtb::Truncado);
    }

    #[test]
    fn truncado_em_qualquer_ponto_da_erro_sem_panico() {
        let bytes = empacotar(&texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]));
        for n in 0..bytes.len() {
            let r = ler_ctb(&bytes[..n], "T");
            assert!(r.is_err(), "cortado em {n} de {} deu Ok", bytes.len());
        }
        assert!(ler_ctb(&bytes, "T").is_ok());
    }

    #[test]
    fn zlib_corrompido() {
        let mut bytes = empacotar(&texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]));
        let meio = 60 + (bytes.len() - 60) / 2;
        bytes[meio] ^= 0xFF;
        let e = ler_ctb(&bytes, "T").unwrap_err();
        assert!(
            matches!(e, ErroCtb::ZlibCorrompido { .. } | ErroCtb::Truncado),
            "{e:?}"
        );
        // Corpo que não é zlib.
        let mut falso = PREFIXO_CTB.to_vec();
        falso.extend_from_slice(&[0; 12]);
        falso.extend_from_slice(b"isto nao e zlib nenhum, de jeito nenhum");
        assert!(matches!(
            ler_ctb(&falso, "T").unwrap_err(),
            ErroCtb::ZlibCorrompido { .. } | ErroCtb::Truncado
        ));
    }

    #[test]
    fn bomba_de_descompressao_e_recusada_pelo_limite() {
        // 16 MiB de zeros viram uns 16 KiB compactados; o cabeçalho mente que são 100 bytes.
        let zeros = vec![b'a'; 16 * 1024 * 1024];
        let corpo = compress_to_vec_zlib(&zeros, 1);
        assert!(corpo.len() < MAX_BYTES_DO_ARQUIVO);
        let mut bytes = PREFIXO_CTB.to_vec();
        bytes.extend_from_slice(&adler32(&corpo).to_le_bytes());
        bytes.extend_from_slice(&100u32.to_le_bytes());
        bytes.extend_from_slice(&(corpo.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&corpo);
        assert_eq!(
            ler_ctb(&bytes, "T").unwrap_err(),
            ErroCtb::TextoGrande {
                maximo: MAX_TEXTO_DESCOMPRIMIDO
            }
        );
        // O cabeçalho que declara um texto enorme é recusado antes de descompactar.
        let mut declara = bytes.clone();
        declara[52..56].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            ler_ctb(&declara, "T").unwrap_err(),
            ErroCtb::TextoGrande { .. }
        ));
        // Arquivo grande demais.
        let enorme = vec![0u8; MAX_BYTES_DO_ARQUIVO + 1];
        assert!(matches!(
            ler_ctb(&enorme, "T").unwrap_err(),
            ErroCtb::ArquivoGrande { .. }
        ));
    }

    #[test]
    fn chaves_desbalanceadas() {
        let ok = texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]);
        let a_mais = format!("{ok}}}\n");
        let a_menos = ok.replacen("}\ncustom_lineweight_table", "\ncustom_lineweight_table", 1);
        let so_fecha = "}\n";
        let so_abre = "plot_style{\n0{\n";
        for t in [a_mais.as_str(), a_menos.as_str(), so_fecha, so_abre] {
            assert!(
                matches!(
                    ler_ctb(&empacotar(t), "T").unwrap_err(),
                    ErroCtb::ChavesDesbalanceadas { .. }
                ),
                "{t}"
            );
        }
    }

    #[test]
    fn linhas_sem_sentido_e_aninhamento_demais() {
        assert!(matches!(
            ler_ctb(&empacotar("plot_style{\nisto nao e nada\n}\n"), "T").unwrap_err(),
            ErroCtb::LinhaInvalida { linha: 2 }
        ));
        assert!(matches!(
            ler_ctb(&empacotar("=sem chave\n"), "T").unwrap_err(),
            ErroCtb::LinhaInvalida { .. }
        ));
        assert!(matches!(
            ler_ctb(&empacotar("{\n}\n"), "T").unwrap_err(),
            ErroCtb::LinhaInvalida { .. }
        ));
        let fundo = "a{\n".repeat(100) + &"}\n".repeat(100);
        assert!(matches!(
            ler_ctb(&empacotar(&fundo), "T").unwrap_err(),
            ErroCtb::ProfundidadeExcessiva { .. }
        ));
        let blocos = "a{\n}\n".repeat(MAX_BLOCOS + 1);
        assert!(matches!(
            ler_ctb(&empacotar(&blocos), "T").unwrap_err(),
            ErroCtb::LimiteExcedido {
                o_que: "blocos",
                ..
            }
        ));
        let linhas = "a=1\n".repeat(MAX_LINHAS + 1);
        assert!(matches!(
            ler_ctb(&empacotar(&linhas), "T").unwrap_err(),
            ErroCtb::LimiteExcedido {
                o_que: "linhas",
                ..
            }
        ));
    }

    #[test]
    fn indices_de_pena_fora_da_faixa() {
        let p = pena_txt("-1", "0", "100");
        for nome in ["255", "999999999999", "-1", "abc", "1.5"] {
            let t = format!("plot_style{{\n{nome}{{\n{p}\n}}\n}}\n");
            assert!(
                matches!(
                    ler_ctb(&empacotar(&t), "T").unwrap_err(),
                    ErroCtb::IndiceDePenaInvalido { .. }
                ),
                "{nome}"
            );
        }
        let dup = texto_com(&[(5, p.clone()), (5, p.clone())], &["0.0"]);
        assert_eq!(
            ler_ctb(&empacotar(&dup), "T").unwrap_err(),
            ErroCtb::PenaRepetida { indice: 5 }
        );
        // 255 penas (0 a 254) é o máximo e passa; sem plot_style é erro.
        let todas: Vec<_> = (0..255).map(|i| (i, p.clone())).collect();
        let l = ler_ctb(&empacotar(&texto_com(&todas, &["0.0"])), "T").unwrap();
        assert_eq!(l.relatorio.penas_lidas, 255);
        assert_eq!(
            ler_ctb(&empacotar("description=\"x\n"), "T").unwrap_err(),
            ErroCtb::SemPenas
        );
    }

    #[test]
    fn valores_absurdos_sao_erro_tipado() {
        let ruim = |color: &str, lw: &str, screen: &str, tabela: &[&str]| {
            ler_ctb(
                &empacotar(&texto_com(&[(0, pena_txt(color, lw, screen))], tabela)),
                "T",
            )
            .unwrap_err()
        };
        for s in ["101", "-1", "NaN", "abc", "99999999999999999999", "1e2"] {
            assert!(
                matches!(
                    ruim("-1", "0", s, &["0.0"]),
                    ErroCtb::ValorInvalido {
                        campo: "screen",
                        ..
                    }
                ),
                "{s}"
            );
        }
        for c in ["abc", "NaN", "4294967296", "-2147483649"] {
            assert!(
                matches!(
                    ruim(c, "0", "100", &["0.0"]),
                    ErroCtb::ValorInvalido { campo: "color", .. }
                ),
                "{c}"
            );
        }
        for l in ["-1", "x", "NaN", "1.5"] {
            assert!(
                matches!(
                    ruim("-1", l, "100", &["0.0"]),
                    ErroCtb::ValorInvalido {
                        campo: "lineweight",
                        ..
                    }
                ),
                "{l}"
            );
        }
        assert!(matches!(
            ruim("-1", "5", "100", &["0.0", "0.1"]),
            ErroCtb::IndiceDeEspessuraForaDaTabela {
                aci: 1,
                indice: 5,
                tamanho: 2
            }
        ));
        assert!(matches!(
            ruim("-1", "9999999999", "100", &["0.0"]),
            ErroCtb::IndiceDeEspessuraForaDaTabela { .. }
        ));
        for e in ["NaN", "inf", "-0.5", "26", "1e308", "abc", ""] {
            assert!(
                matches!(
                    ruim("-1", "0", "100", &["0.0", e]),
                    ErroCtb::EspessuraInvalida { indice: 1, .. }
                ),
                "{e}"
            );
        }
    }

    #[test]
    fn lineweight_sem_tabela_e_erro_mas_sem_uso_passa() {
        let p = pena_txt("-1", "2", "100");
        let t = format!("plot_style{{\n0{{\n{p}\n}}\n}}\n");
        assert_eq!(
            ler_ctb(&empacotar(&t), "T").unwrap_err(),
            ErroCtb::SemTabelaDeEspessuras
        );
        let p0 = pena_txt("-1", "0", "100");
        let t0 = format!("plot_style{{\n0{{\n{p0}\n}}\n}}\n");
        assert!(ler_ctb(&empacotar(&t0), "T").is_ok());
        // Índice da tabela de espessuras absurdo.
        let t1 = format!("{t0}custom_lineweight_table{{\n99999999=0.1\n}}\n");
        assert!(matches!(
            ler_ctb(&empacotar(&t1), "T").unwrap_err(),
            ErroCtb::ValorInvalido { aci: 0, .. }
        ));
    }

    #[test]
    fn texto_em_windows_1252_e_lido_com_aviso() {
        // A descrição "Tabela do escritório – ção" gravada em Windows-1252 (ANSI do Windows).
        let base = texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]);
        let ansi = base.replacen(
            "description=\"Teste",
            "description=\"Tabela do escrit\u{f3}rio \u{2013} \u{e7}\u{e3}o",
            1,
        );
        // Troca cada caractere não ASCII pelo byte do Windows-1252.
        let mut bytes = Vec::new();
        for c in ansi.chars() {
            bytes.push(match c {
                '\u{2013}' => 0x96,
                c if (c as u32) < 0x100 => c as u8,
                c => panic!("fora do teste: {c}"),
            });
        }
        assert!(String::from_utf8(bytes.clone()).is_err());
        let l = ler_ctb(&empacotar_com(PREFIXO_CTB, &bytes), "T").expect("lê como Windows-1252");
        assert_eq!(l.tabela.descricao, "Tabela do escritório – ção");
        assert_eq!(l.relatorio.avisos.len(), 1, "{:?}", l.relatorio.avisos);
        assert!(l.relatorio.avisos[0].contains("Windows-1252"));
    }

    #[test]
    fn texto_utf8_valido_nao_gera_aviso_de_codificacao() {
        let t = texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]).replacen(
            "Teste",
            "Escritório ção",
            1,
        );
        let l = ler_ctb(&empacotar(&t), "T").unwrap();
        assert_eq!(l.tabela.descricao, "Escritório ção");
        assert!(l.relatorio.avisos.is_empty(), "{:?}", l.relatorio.avisos);
    }

    #[test]
    fn texto_com_bytes_soltos_nunca_e_recusado_por_codificacao() {
        // Todos os bytes de 0x80 a 0xFF numa descrição: nenhum erro de codificação.
        let mut bytes = texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]).into_bytes();
        bytes.extend((0x80u8..=0xFF).collect::<Vec<_>>());
        let l = ler_ctb(&empacotar_com(PREFIXO_CTB, &bytes), "T");
        if let Err(e) = l {
            assert!(
                !e.to_string().contains("UTF-8"),
                "o erro não pode ser de codificação: {e}"
            );
        }
    }

    #[test]
    fn nome_invalido_da_tabela_e_erro_tipado() {
        let bytes = empacotar(&texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]));
        assert_eq!(
            ler_ctb(&bytes, "").unwrap_err(),
            ErroCtb::TabelaInvalida(ErroDaTabela::NomeVazio)
        );
    }

    #[test]
    fn avisos_quando_o_cabecalho_mente_nos_tamanhos() {
        let mut bytes = empacotar(&texto_com(&[(0, pena_txt("-1", "0", "100"))], &["0.0"]));
        bytes[48] ^= 0xFF; // Adler
        bytes[52] ^= 0x01; // tamanho do texto
        let l = ler_ctb(&bytes, "T").unwrap();
        assert_eq!(l.relatorio.avisos.len(), 2, "{:?}", l.relatorio.avisos);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn corpo_qualquer_nunca_entra_em_panico(corpo in proptest::collection::vec(any::<u8>(), 0..400)) {
            let mut bytes = PREFIXO_CTB.to_vec();
            bytes.extend_from_slice(&[0; 12]);
            bytes.extend_from_slice(&corpo);
            let _ = ler_ctb(&bytes, "T");
            let _ = ler_ctb(&corpo, "T");
        }

        #[test]
        fn texto_qualquer_nunca_entra_em_panico(texto in "[ -~\n\r{}=\"0-9a-z_.-]{0,300}") {
            let _ = ler_ctb(&empacotar(&texto), "T");
        }

        #[test]
        fn arquivo_valido_com_um_byte_mexido_nunca_entra_em_panico(pos in 0usize..4000, novo in any::<u8>()) {
            let mut bytes = gravar_ctb(&tabela_variada());
            let i = pos % bytes.len();
            bytes[i] = novo;
            let _ = ler_ctb(&bytes, "T");
        }
    }
}
