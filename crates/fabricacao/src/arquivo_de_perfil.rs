//! O perfil em arquivo (`.axperfil`): o perfil inteiro, com a máquina CNC e a ficha dela, para levar de um
//! computador a outro ou de uma empresa a outra.
//!
//! São só dados em JSON; nada do arquivo é executado. O arquivo vem de fora, então é tratado como dado não
//! confiável. A versão se olha antes do resto, e só entra o que passa em tudo, nesta ordem (para no primeiro
//! erro): tamanho; JSON, com `tipo` e `versao` (um arquivo de máquina é recusado com outra mensagem);
//! `versao` do envelope; envelope inteiro, sem campo a mais; `versao_formato` do perfil; a marca de teste,
//! tirada do JSON antes de o perfil ser lido; o perfil, com `Perfil::de_json`; nome aparado; limites (parte
//! A-2); `Perfil::validar`; e, com máquina de corte e G-code, o autoteste da máquina (o mesmo do `.axmaq`).
//!
//! A marca de teste ("testado no destino") não sai no arquivo e não entra na leitura. Ela descreve um teste
//! feito pela empresa que exportou, leva o nome de uma pessoa, e qualquer um poderia escrevê-la à mão. O
//! arquivo que a trouxer entra sem ela, e quem importa é avisado.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use modelo::Medida;

use crate::arquivo_de_maquina::{self, PROBLEMAS_MAXIMO, cortar, ler_arquivo_de_maquina};
use crate::maquina_no_perfil::{ErroAoSalvar, arquivo_da_maquina};
use crate::perfil::{DIAMETRO_MAXIMO_DA_FRESA_MM, ErroPerfil, Perfil, VERSAO_FORMATO_PERFIL};

/// O valor do campo `tipo`: diz que o JSON é um arquivo de perfil.
pub const TIPO_DO_ARQUIVO: &str = "axiordos_perfil";
/// A versão que este programa escreve, e a maior que ele lê.
pub const VERSAO_DO_ARQUIVO: u64 = 1;
/// Maior arquivo aceito, em bytes: o mesmo do `.axmaq` (1 MB).
pub const TAMANHO_MAXIMO: usize = crate::arquivo_de_maquina::TAMANHO_MAXIMO;
/// Maior nome de perfil, de sistema de códigos e de ficha, em caracteres.
pub const NOME_MAXIMO: usize = 80;
/// Maior título de coluna e maior texto de `lista.textos`, em caracteres.
pub const TEXTO_DA_LISTA_MAXIMO: usize = 80;
/// Maior texto de uma coluna de texto fixo, em caracteres.
pub const TEXTO_DA_COLUNA_MAXIMO: usize = 300;
/// Maior nome de camada do DXF e maior código de etiqueta, em caracteres. O R12 aceita menos (31): isso é de `validar`.
pub const NOME_DE_CAMADA_MAXIMO: usize = 100;
/// Maior número de colunas da lista.
pub const COLUNAS_MAXIMAS: usize = 100;
/// Maior número de brocas e de espessuras aceitas.
pub const ITENS_MAXIMOS: usize = 100;
/// Maior número de ferramentas da máquina, e de usos de cada uma (são quatro: contorno, rasgo, rebaixo e furo).
pub const FERRAMENTAS_MAXIMAS: usize = 100;
pub const USOS_DA_FERRAMENTA_MAXIMOS: usize = 4;
/// Maior ficha de exemplo: linhas e tamanho de cada linha, em caracteres.
pub const LINHAS_DO_EXEMPLO_MAXIMAS: usize = 2000;
pub const LINHA_DO_EXEMPLO_MAXIMA: usize = 300;
/// Menor altura segura, em milímetros, para o arquivo de fora. Quem escreve em metros (0,015) teria o
/// movimento rápido encostado na chapa. Só vale acima de zero: zero e negativo são de `validar`.
const ALTURA_SEGURA_MINIMA_MM: f64 = 2.0;
/// Maior caminho de campo que o programa não conhece e que sai na lista, em caracteres.
const CAMINHO_DO_CAMPO_MAXIMO: usize = 80;

/// Partes do perfil que o serde já confere campo a campo (`deny_unknown_fields`): a leitura não desce nelas.
/// Sem isso, um campo que o programa lê e não regrava (ex.: `"usos": []` na broca) seria tomado por campo
/// desconhecido.
const NAO_DESCE_NO_CAMPO: [&str; 3] = ["maquina", "ficha_da_maquina", "plano.nesting"];

/// Campos que o programa lê mas não regrava quando têm o valor padrão ou nulo (o `skip_serializing_if` de
/// `perfil.rs`). Sem esta lista, um campo assim seria tomado por "campo que o programa não conhece". Um
/// item de lista aparece com `[]` no lugar do índice. Os de dentro de `NAO_DESCE_NO_CAMPO` não entram aqui.
const CAMPOS_CONHECIDOS_SEM_REGRAVAR: [&str; 14] = [
    "maquina",
    "ficha_da_maquina",
    "conferir_no_destino",
    "plano.nesting",
    "identificacao.saidas.chapas",
    "identificacao.saidas.gcode",
    "lista.cabecalho",
    "lista.primeiro_lado",
    "lista.textos.chapa_com_veio",
    "lista.textos.chapa_sem_veio",
    "lista.textos.pode_girar",
    "lista.textos.nao_pode_girar",
    "lista.colunas[].texto",
    "usinagem.alivio_de_canto",
];
/// São seis as faces do modelo: uma lista maior só repete.
pub const FACES_MAXIMAS: usize = 6;
/// Maior sobra para esquadrejar, em milímetros. Só vale para o arquivo de fora (decisão 12): o maior valor
/// do código, dos testes e dos perfis de fábrica é 10 mm, e um perfil da pasta acima disso continua abrindo.
pub const SOBRA_MAXIMA_MM: f64 = 100.0;
/// Maior alívio de canto (raio), em milímetros: metade do maior diâmetro de fresa. Só vale para o arquivo de
/// fora (decisão 12). Um raio de 500 mm viraria um círculo de 1000 mm no DXF, sem aviso.
pub const ALIVIO_MAXIMO_MM: f64 = DIAMETRO_MAXIMO_DA_FRESA_MM / 2.0;
/// Quantos pontos de conferir no destino o perfil leva. É o mesmo de `Perfil::validar`.
const PONTOS_PARA_CONFERIR_MAXIMO: usize = 20;

/// Onde um texto aparece: diz o que ele pode ter além do comum.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Onde {
    /// Uma linha só: nenhuma quebra, nenhum seletor de variação.
    Linha,
    /// A observação da ficha: várias linhas, e o emoji comum (`⚠️`, com U+FE0F) passa.
    Observacao,
    /// Um ponto de conferir no destino: uma linha, e o emoji comum passa. O controle é conferido à parte,
    /// só com U+2028 e U+2029 (o resto é de `validar`).
    Ponto,
}

/// Um perfil lido de um arquivo, já conferido, e o que dizer dele.
#[derive(Clone, Debug, PartialEq)]
pub struct PerfilDoArquivo {
    /// Sem a marca de teste (ver o módulo).
    pub perfil: Perfil,
    /// O arquivo trazia uma marca de teste, que não entrou.
    pub tinha_marca: bool,
    /// O que o autoteste da máquina não soube julgar.
    pub avisos_da_maquina: Vec<String>,
    /// Caminhos do perfil que o arquivo trouxe e o programa não lê nem regrava (ex.:
    /// `usinagem.momento_da_usinagem`). Limpos e cortados em 80 caracteres. O arquivo é aceito assim mesmo.
    pub campos_ignorados: Vec<String>,
}

/// Por que o arquivo de perfil não é aceito.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDoArquivoDePerfil {
    /// Maior que [`TAMANHO_MAXIMO`].
    MuitoGrande,
    /// O JSON está estragado ou incompleto. O texto cita o arquivo, então sai sem controle e cortado.
    Json(String),
    /// É um arquivo de máquina (`.axmaq`), não de perfil.
    DeMaquina,
    /// O `tipo` não é o de um arquivo de perfil.
    OutroTipo,
    /// Feito por um programa mais novo: a versão se olha antes do resto.
    VersaoMaisNova,
    /// A `versao` ou a `versao_formato` falta ou não é um número a partir de 1.
    VersaoInvalida,
    /// O perfil não vale (`Perfil::validar` ou os limites). Os [`PROBLEMAS_MAXIMO`] primeiros e a conta
    /// dos outros.
    Problemas {
        primeiros: Vec<ErroPerfil>,
        outros: usize,
    },
    /// A máquina do perfil não passou no autoteste.
    Maquina(String),
}

impl fmt::Display for ErroDoArquivoDePerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoArquivoDePerfil::MuitoGrande => {
                write!(f, "o arquivo tem mais de 1 MB: não é um arquivo de perfil")
            }
            ErroDoArquivoDePerfil::Json(motivo) => write!(
                f,
                "o arquivo de perfil está estragado ou incompleto (detalhe técnico: {motivo})"
            ),
            ErroDoArquivoDePerfil::DeMaquina => write!(
                f,
                "é um arquivo de máquina, não de perfil: use \"Importar máquina…\""
            ),
            ErroDoArquivoDePerfil::OutroTipo => {
                write!(f, "não é um arquivo de perfil do Axiordos")
            }
            ErroDoArquivoDePerfil::VersaoMaisNova => write!(
                f,
                "o arquivo de perfil foi feito por um programa mais novo: atualize o programa"
            ),
            ErroDoArquivoDePerfil::VersaoInvalida => write!(
                f,
                "a versão do arquivo de perfil não é um número a partir de 1"
            ),
            ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
                let mut partes: Vec<String> = primeiros.iter().map(ToString::to_string).collect();
                if *outros > 0 {
                    partes.push(format!("e mais {outros}"));
                }
                write!(
                    f,
                    "o perfil do arquivo tem problemas: {}",
                    partes.join("; ")
                )
            }
            ErroDoArquivoDePerfil::Maquina(motivo) => write!(
                f,
                "a máquina do perfil não passou no teste do programa: {motivo}"
            ),
        }
    }
}

impl std::error::Error for ErroDoArquivoDePerfil {}

/// O motivo de um JSON ruim: troca cada caractere de controle por espaço (o texto vem do arquivo) e corta
/// em [`arquivo_de_maquina::MOTIVO_DO_JSON_MAXIMO`] caracteres. Todo `Json` passa por aqui.
fn motivo_do_json(motivo: &str) -> ErroDoArquivoDePerfil {
    ErroDoArquivoDePerfil::Json(cortar(&limpar(motivo)))
}

/// O erro de `Perfil::de_json`: tira o prefixo e o fim ` at line …`. O último ` at line ` é o da posição
/// no arquivo; um texto citado pode trazer a mesma frase antes dele.
fn motivo_do_perfil(erro: String) -> ErroDoArquivoDePerfil {
    let sem_prefixo = erro
        .strip_prefix("JSON inválido: ")
        .unwrap_or(erro.as_str());
    let motivo = match sem_prefixo.rfind(" at line ") {
        Some(i) => &sem_prefixo[..i],
        None => sem_prefixo,
    };
    motivo_do_json(motivo)
}

/// Só o começo do arquivo: um de versão mais nova pode ter campos que este programa não conhece, e a
/// resposta certa é "atualize", não "campo desconhecido".
#[derive(Deserialize)]
struct Cabecalho {
    #[serde(default)]
    tipo: Value,
    #[serde(default)]
    versao: Value,
}

/// O envelope inteiro. O `perfil` fica como `Value` até a versão do perfil ser olhada. `tipo` e `versao`
/// já foram olhados em [`Cabecalho`]: aqui estão para o envelope recusar campo a mais.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(rename = "tipo")]
    _tipo: String,
    #[serde(rename = "versao")]
    _versao: u64,
    perfil: Value,
}

/// Um caminho sem os índices: `lista.colunas[3].texto` vira `lista.colunas[].texto`.
fn sem_indices(caminho: &str) -> String {
    let mut saida = String::new();
    let mut dentro_do_indice = false;
    for c in caminho.chars() {
        match c {
            '[' => {
                dentro_do_indice = true;
                saida.push('[');
            }
            ']' if dentro_do_indice => {
                dentro_do_indice = false;
                saida.push(']');
            }
            _ if dentro_do_indice => {}
            _ => saida.push(c),
        }
    }
    saida
}

/// Anda pelo JSON que veio e pelo que o programa regravaria, em paralelo: objeto pela chave, lista pela
/// posição. Chave que veio e não volta entra na lista, sem descer nela. O valor diferente não interessa.
fn campos_ignorados_em(
    recebido: &Value,
    regravado: &Value,
    caminho: &str,
    saida: &mut Vec<String>,
) {
    match (recebido, regravado) {
        (Value::Object(lidos), Value::Object(volta)) => {
            for (chave, valor) in lidos {
                let caminho_da_chave = if caminho.is_empty() {
                    chave.clone()
                } else {
                    format!("{caminho}.{chave}")
                };
                match volta.get(chave) {
                    Some(igual) => {
                        if !NAO_DESCE_NO_CAMPO.contains(&caminho_da_chave.as_str()) {
                            campos_ignorados_em(valor, igual, &caminho_da_chave, saida);
                        }
                    }
                    None => {
                        let conhecido = CAMPOS_CONHECIDOS_SEM_REGRAVAR
                            .contains(&sem_indices(&caminho_da_chave).as_str());
                        if !conhecido {
                            saida.push(caminho_da_chave);
                        }
                    }
                }
            }
        }
        (Value::Array(lidos), Value::Array(volta)) => {
            for (i, valor) in lidos.iter().enumerate() {
                let caminho_do_item = format!("{caminho}[{i}]");
                match volta.get(i) {
                    Some(igual) => campos_ignorados_em(valor, igual, &caminho_do_item, saida),
                    None => saida.push(caminho_do_item),
                }
            }
        }
        _ => {}
    }
}

/// Os caminhos que o arquivo trouxe e o programa não lê nem regrava, limpos e cortados. Calcula-se depois
/// de `limites` e `validar` passarem.
fn campos_ignorados(
    recebido: &Value,
    perfil: &Perfil,
) -> Result<Vec<String>, ErroDoArquivoDePerfil> {
    let regravado = serde_json::to_value(perfil).map_err(|e| motivo_do_json(&e.to_string()))?;
    let mut caminhos = Vec::new();
    campos_ignorados_em(recebido, &regravado, "", &mut caminhos);
    Ok(caminhos
        .iter()
        .map(|caminho| {
            let limpo = limpar(caminho);
            if limpo.chars().count() > CAMINHO_DO_CAMPO_MAXIMO {
                let mut curto: String = limpo.chars().take(CAMINHO_DO_CAMPO_MAXIMO - 1).collect();
                curto.push('…');
                curto
            } else {
                limpo
            }
        })
        .collect())
}

/// O envelope como é escrito, na ordem dos campos. `perfil` é a referência, para manter a ordem do
/// [`Perfil`] (um `Value` embaralharia).
#[derive(Serialize)]
struct EnvelopeDeEscrita<'a> {
    tipo: &'static str,
    versao: u64,
    perfil: &'a Perfil,
}

/// A recusa com os problemas: os [`PROBLEMAS_MAXIMO`] primeiros e a conta dos outros.
fn recusa_de_problemas(problemas: Vec<ErroPerfil>) -> ErroDoArquivoDePerfil {
    let outros = problemas.len().saturating_sub(PROBLEMAS_MAXIMO);
    // Campo e mensagem podem trazer texto do arquivo (ex.: um nome de ferramenta): saem limpos.
    let primeiros = problemas
        .into_iter()
        .take(PROBLEMAS_MAXIMO)
        .map(|p| ErroPerfil {
            campo: limpar(&p.campo),
            mensagem: limpar(&p.mensagem),
        })
        .collect();
    ErroDoArquivoDePerfil::Problemas { primeiros, outros }
}

fn problema(campo: &str, mensagem: impl Into<String>) -> ErroPerfil {
    ErroPerfil {
        campo: campo.to_owned(),
        mensagem: mensagem.into(),
    }
}

/// Controle e quebra de linha: não cabem num texto de uma linha. A quebra passa só onde `quebra` for
/// verdadeiro (a observação da ficha, que tem várias linhas).
fn e_de_controle(c: char, quebra: bool) -> bool {
    (c.is_control() && !(quebra && c == '\n')) || c == '\u{2028}' || c == '\u{2029}'
}

/// Caracteres que não se veem, mudam a direção do texto ou se juntam à letra anterior. Um nome com um deles
/// parece igual a outro, e seria tomado por um nome livre. Preenchimentos de outros alfabetos (U+3164,
/// U+FFA0, U+2800) e seletores de variação (U+FE00 a U+FE0F, U+E0000 a U+E0FFF) também entram.
fn e_invisivel(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// O texto que vem do arquivo, pronto para uma mensagem: cada caractere de controle ou invisível vira espaço.
/// Sem quebra de linha, nem a de `observacoes`: nenhuma mensagem nossa precisa dela.
fn limpar(texto: &str) -> String {
    texto
        .chars()
        .map(|c| {
            if e_de_controle(c, false) || e_invisivel(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Só no nome do perfil: acento solto (U+0300 a U+036F) e espaço que não é o comum (U+0020, um de cada vez).
/// Quem já deu controle ou invisível não dá mais um problema aqui: uma mensagem por problema.
fn separacao_do_nome(erros: &mut Vec<ErroPerfil>, campo: &str, nome: &str) {
    let letras: Vec<char> = nome.chars().collect();
    if letras
        .iter()
        .any(|&c| ('\u{0300}'..='\u{036F}').contains(&c) && !e_invisivel(c))
    {
        erros.push(problema(
            campo,
            "tem acento separado da letra: escreva o nome de novo",
        ));
    }
    let espaco_estranho = letras.iter().enumerate().any(|(i, &c)| {
        let espaco_que_nao_e_o_comum = c.is_whitespace() && c != ' ' && !e_de_controle(c, false);
        let dois_espacos = c == ' ' && letras.get(i + 1) == Some(&' ');
        espaco_que_nao_e_o_comum || dois_espacos
    });
    if espaco_estranho {
        erros.push(problema(campo, "tem espaço repetido ou que não é o comum"));
    }
}

/// O primeiro problema do nome digitado para um perfil novo, ou `None`. São as conferências de `limites` para
/// o nome do arquivo (controle, invisível, acento solto e espaço), na mesma ordem. O tamanho não entra: quem
/// chama confere antes. A mensagem vem sem o ponto final, para caber em `O nome {mensagem}.`.
pub fn problema_do_nome(nome: &str) -> Option<String> {
    if nome.chars().any(|c| e_de_controle(c, false)) {
        return Some("tem caractere de controle".to_owned());
    }
    if nome.chars().any(e_invisivel) {
        return Some("tem caractere invisível".to_owned());
    }
    let mut erros = Vec::new();
    separacao_do_nome(&mut erros, "", nome);
    erros.into_iter().next().map(|erro| erro.mensagem)
}

/// Um texto do arquivo: o tamanho em caracteres, e as duas conferências, uma mensagem cada.
fn texto_ate(erros: &mut Vec<ErroPerfil>, campo: &str, texto: &str, maximo: usize, onde: Onde) {
    let tamanho = texto.chars().count();
    if tamanho > maximo {
        erros.push(problema(
            campo,
            format!("tem {tamanho} caracteres, e o limite é {maximo}"),
        ));
    }
    let quebra = onde == Onde::Observacao;
    if texto.chars().any(|c| e_de_controle(c, quebra)) {
        erros.push(problema(campo, "tem caractere de controle"));
    }
    invisivel_em(erros, campo, texto, onde);
}

/// Só a conferência de caractere invisível. O emoji comum (U+FE0F, em `⚠️`) passa onde o texto não é de
/// uma linha só: a observação e o ponto de conferir. Nos outros textos continua recusado.
fn invisivel_em(erros: &mut Vec<ErroPerfil>, campo: &str, texto: &str, onde: Onde) {
    let emoji_passa = onde != Onde::Linha;
    if texto
        .chars()
        .any(|c| e_invisivel(c) && !(emoji_passa && c == '\u{FE0F}'))
    {
        erros.push(problema(campo, "tem caractere invisível"));
    }
}

/// Uma lista do arquivo. Acima do limite, aponta só a lista: os itens não são percorridos. Devolve se
/// pode percorrer os itens.
fn lista_ate(erros: &mut Vec<ErroPerfil>, campo: &str, quantidade: usize, maximo: usize) -> bool {
    if quantidade > maximo {
        erros.push(problema(
            campo,
            format!("tem {quantidade} itens, e o limite é {maximo}"),
        ));
        return false;
    }
    true
}

/// Um tamanho em milímetro que só olha para cima: zero e negativo já são de `validar`.
fn mm_ate(erros: &mut Vec<ErroPerfil>, campo: &str, medida: Medida, maximo: f64) {
    if medida.mm() > maximo {
        erros.push(problema(
            campo,
            format!("tem {} mm, e o limite é {maximo} mm", medida.mm()),
        ));
    }
}

/// Os limites do arquivo de fora (parte A-2): tamanho de texto e de lista, caracteres que não se veem e os
/// dois tetos em milímetro. Junta todos os problemas, sem parar no primeiro.
fn limites(perfil: &Perfil) -> Vec<ErroPerfil> {
    let mut erros = Vec::new();

    let identificacao = &perfil.identificacao;
    texto_ate(
        &mut erros,
        "identificacao.nome",
        &identificacao.nome,
        NOME_MAXIMO,
        Onde::Linha,
    );
    separacao_do_nome(&mut erros, "identificacao.nome", &identificacao.nome);
    if let Some(sistema) = &identificacao.sistema_codigo_externo {
        texto_ate(
            &mut erros,
            "identificacao.sistema_codigo_externo",
            sistema,
            NOME_MAXIMO,
            Onde::Linha,
        );
    }

    let lista = &perfil.lista;
    if lista_ate(
        &mut erros,
        "lista.colunas",
        lista.colunas.len(),
        COLUNAS_MAXIMAS,
    ) {
        for (i, coluna) in lista.colunas.iter().enumerate() {
            texto_ate(
                &mut erros,
                &format!("lista.colunas[{i}].titulo"),
                &coluna.titulo,
                TEXTO_DA_LISTA_MAXIMO,
                Onde::Linha,
            );
            if let Some(texto) = &coluna.texto {
                texto_ate(
                    &mut erros,
                    &format!("lista.colunas[{i}].texto"),
                    texto,
                    TEXTO_DA_COLUNA_MAXIMO,
                    Onde::Linha,
                );
            }
        }
    }
    let textos = &lista.textos;
    for (campo, texto) in [
        ("veio_comprimento", &textos.veio_comprimento),
        ("veio_largura", &textos.veio_largura),
        ("veio_indiferente", &textos.veio_indiferente),
        ("tipo_chapa", &textos.tipo_chapa),
        ("tipo_fita", &textos.tipo_fita),
        ("tipo_outro", &textos.tipo_outro),
        ("tipo_ferragem", &textos.tipo_ferragem),
        ("simbolo_fita", &textos.simbolo_fita),
        ("chapa_com_veio", &textos.chapa_com_veio),
        ("chapa_sem_veio", &textos.chapa_sem_veio),
        ("pode_girar", &textos.pode_girar),
        ("nao_pode_girar", &textos.nao_pode_girar),
    ] {
        texto_ate(
            &mut erros,
            &format!("lista.textos.{campo}"),
            texto,
            TEXTO_DA_LISTA_MAXIMO,
            Onde::Linha,
        );
    }

    let usinagem = &perfil.usinagem;
    let camadas = &usinagem.camadas;
    for (campo, modelo) in [
        ("furo_face", &camadas.furo_face),
        ("furo_escareado", &camadas.furo_escareado),
        ("furo_borda", &camadas.furo_borda),
        ("rasgo", &camadas.rasgo),
        ("rebaixo", &camadas.rebaixo),
        ("recorte", &camadas.recorte),
        ("contorno", &camadas.contorno),
    ] {
        texto_ate(
            &mut erros,
            &format!("usinagem.camadas.{campo}"),
            modelo,
            NOME_DE_CAMADA_MAXIMO,
            Onde::Linha,
        );
    }
    lista_ate(
        &mut erros,
        "usinagem.brocas",
        usinagem.brocas.len(),
        ITENS_MAXIMOS,
    );
    lista_ate(
        &mut erros,
        "usinagem.faces_usinadas",
        usinagem.faces_usinadas.len(),
        FACES_MAXIMAS,
    );
    if let Some(alivio) = usinagem.alivio_de_canto {
        mm_ate(
            &mut erros,
            "usinagem.alivio_de_canto",
            alivio,
            ALIVIO_MAXIMO_MM,
        );
    }

    texto_ate(
        &mut erros,
        "etiquetas.conteudo_do_codigo",
        &perfil.etiquetas.conteudo_do_codigo,
        NOME_DE_CAMADA_MAXIMO,
        Onde::Linha,
    );

    let medidas = &perfil.medidas;
    mm_ate(
        &mut erros,
        "medidas.sobra_esquadrejar",
        medidas.sobra_esquadrejar,
        SOBRA_MAXIMA_MM,
    );
    lista_ate(
        &mut erros,
        "medidas.espessuras_aceitas",
        medidas.espessuras_aceitas.len(),
        ITENS_MAXIMOS,
    );

    if let Some(ficha) = &perfil.ficha_da_maquina {
        texto_ate(
            &mut erros,
            "ficha_da_maquina.nome",
            &ficha.nome,
            NOME_MAXIMO,
            Onde::Linha,
        );
        for (campo, texto) in [
            ("fabricante", &ficha.fabricante),
            ("modelo", &ficha.modelo),
            ("comando", &ficha.comando),
        ] {
            if let Some(texto) = texto {
                texto_ate(
                    &mut erros,
                    &format!("ficha_da_maquina.{campo}"),
                    texto,
                    NOME_MAXIMO,
                    Onde::Linha,
                );
            }
        }
        if let Some(observacoes) = &ficha.observacoes {
            texto_ate(
                &mut erros,
                "ficha_da_maquina.observacoes",
                observacoes,
                arquivo_de_maquina::OBSERVACOES_MAXIMO,
                Onde::Observacao,
            );
        }
        if let Some(exemplo) = &ficha.exemplo_de_saida
            && lista_ate(
                &mut erros,
                "ficha_da_maquina.exemplo_de_saida",
                exemplo.len(),
                LINHAS_DO_EXEMPLO_MAXIMAS,
            )
        {
            for (i, linha) in exemplo.iter().enumerate() {
                texto_ate(
                    &mut erros,
                    &format!("ficha_da_maquina.exemplo_de_saida[{i}]"),
                    linha,
                    LINHA_DO_EXEMPLO_MAXIMA,
                    Onde::Linha,
                );
            }
        }
    }

    if let Some(maquina) = &perfil.maquina {
        let altura = maquina.mesa.altura_segura.mm();
        if altura > 0.0 && altura < ALTURA_SEGURA_MINIMA_MM {
            erros.push(problema(
                "maquina.mesa.altura_segura",
                format!("tem {altura} mm, e o mínimo é {ALTURA_SEGURA_MINIMA_MM} mm"),
            ));
        }
        if lista_ate(
            &mut erros,
            "maquina.ferramentas",
            maquina.ferramentas.len(),
            FERRAMENTAS_MAXIMAS,
        ) {
            for (i, ferramenta) in maquina.ferramentas.iter().enumerate() {
                invisivel_em(
                    &mut erros,
                    &format!("maquina.ferramentas[{i}].nome"),
                    &ferramenta.nome,
                    Onde::Linha,
                );
                lista_ate(
                    &mut erros,
                    &format!("maquina.ferramentas[{i}].usos"),
                    ferramenta.usos.len(),
                    USOS_DA_FERRAMENTA_MAXIMOS,
                );
            }
        }
    }

    // Com mais de 20 pontos, `validar` já aponta a quantidade e não há o que percorrer.
    if perfil.conferir_no_destino.len() <= PONTOS_PARA_CONFERIR_MAXIMO {
        for (i, ponto) in perfil.conferir_no_destino.iter().enumerate() {
            let campo = format!("conferir_no_destino[{i}]");
            // Só U+2028 e U+2029 aqui: os outros controles são de `validar`, e não se repetem.
            if ponto.chars().any(|c| c == '\u{2028}' || c == '\u{2029}') {
                erros.push(problema(&campo, "tem caractere de controle"));
            }
            invisivel_em(&mut erros, &campo, ponto, Onde::Ponto);
        }
    }

    erros
}

/// Lê, valida e testa um arquivo de perfil. Só devolve um perfil que passou em tudo (ver o módulo).
pub fn ler_arquivo_de_perfil(bytes: &[u8]) -> Result<PerfilDoArquivo, ErroDoArquivoDePerfil> {
    if bytes.len() > TAMANHO_MAXIMO {
        return Err(ErroDoArquivoDePerfil::MuitoGrande);
    }
    // Alguns editores do Windows põem a marca de ordem de bytes no começo.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let cabecalho: Cabecalho =
        serde_json::from_slice(bytes).map_err(|e| motivo_do_json(&e.to_string()))?;
    match cabecalho.tipo.as_str() {
        Some(tipo) if tipo == TIPO_DO_ARQUIVO => {}
        Some(tipo) if tipo == arquivo_de_maquina::TIPO_DO_ARQUIVO => {
            return Err(ErroDoArquivoDePerfil::DeMaquina);
        }
        _ => return Err(ErroDoArquivoDePerfil::OutroTipo),
    }
    match cabecalho.versao.as_u64() {
        None | Some(0) => return Err(ErroDoArquivoDePerfil::VersaoInvalida),
        Some(versao) if versao > VERSAO_DO_ARQUIVO => {
            return Err(ErroDoArquivoDePerfil::VersaoMaisNova);
        }
        Some(_) => {}
    }
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|e| motivo_do_json(&e.to_string()))?;
    let mut valor = envelope.perfil;
    if !valor.is_object() {
        return Err(motivo_do_json("o campo `perfil` não é um objeto JSON"));
    }
    match valor.get("versao_formato").and_then(Value::as_u64) {
        Some(versao) if versao >= 1 => {
            if versao > u64::from(VERSAO_FORMATO_PERFIL) {
                return Err(ErroDoArquivoDePerfil::VersaoMaisNova);
            }
        }
        _ => return Err(ErroDoArquivoDePerfil::VersaoInvalida),
    }
    // A marca sai antes de o perfil ser lido: ela tem três campos obrigatórios, e uma marca estragada
    // recusaria o arquivo inteiro. `null` é o mesmo que não ter marca.
    let tinha_marca = match valor
        .as_object_mut()
        .and_then(|o| o.remove("situacao_do_teste"))
    {
        Some(marca) => !marca.is_null(),
        None => false,
    };
    let mut perfil = Perfil::de_json(&valor.to_string()).map_err(motivo_do_perfil)?;
    perfil.identificacao.nome = perfil.identificacao.nome.trim().to_owned();
    perfil.versao_formato = perfil.versao_necessaria();
    // Os limites vêm antes de `validar`, que compara título com título e ficaria lento com milhares de colunas.
    let fora_do_limite = limites(&perfil);
    if !fora_do_limite.is_empty() {
        return Err(recusa_de_problemas(fora_do_limite));
    }

    let problemas = perfil.validar();
    if !problemas.is_empty() {
        return Err(recusa_de_problemas(problemas));
    }
    let campos_ignorados = campos_ignorados(&valor, &perfil)?;

    // Sem `corte` ou sem `gcode` não há G-code a testar: vale só a validação acima.
    let mut avisos_da_maquina = Vec::new();
    let com_teste = perfil
        .maquina
        .as_ref()
        .is_some_and(|m| m.corte.is_some() && m.gcode.is_some());
    if com_teste {
        // Só o erro de dentro da máquina: o "o arquivo não seria aceito de volta" é do programa, não de quem lê.
        let texto = arquivo_da_maquina(&perfil).map_err(|e| match e {
            ErroAoSalvar::NaoSeriaAceito(erro) => {
                ErroDoArquivoDePerfil::Maquina(limpar(&erro.to_string()))
            }
            outro => ErroDoArquivoDePerfil::Maquina(limpar(&outro.to_string())),
        })?;
        let lido = ler_arquivo_de_maquina(texto.as_bytes())
            .map_err(|e| ErroDoArquivoDePerfil::Maquina(limpar(&e.to_string())))?;
        avisos_da_maquina = lido.avisos;
    }

    Ok(PerfilDoArquivo {
        perfil,
        tinha_marca,
        avisos_da_maquina,
        campos_ignorados,
    })
}

/// O perfil em arquivo (UTF-8), sem a marca de teste. Só devolve o texto que [`ler_arquivo_de_perfil`]
/// leria de volta: o que não passaria na leitura não é gravado.
pub fn arquivo_do_perfil(perfil: &Perfil) -> Result<String, ErroDoArquivoDePerfil> {
    let mut gravado = perfil.clone();
    gravado.situacao_do_teste = None;
    gravado.versao_formato = gravado.versao_necessaria();
    let texto = serde_json::to_string_pretty(&EnvelopeDeEscrita {
        tipo: TIPO_DO_ARQUIVO,
        versao: VERSAO_DO_ARQUIVO,
        perfil: &gravado,
    })
    .map_err(|e| motivo_do_json(&e.to_string()))?;
    let lido = ler_arquivo_de_perfil(texto.as_bytes())?;
    // O que sai tem de voltar igual (com o nome aparado, como a leitura o deixa): se a leitura mudasse
    // algo, o programa não grava um arquivo que não seria o mesmo perfil.
    let mut esperado = gravado;
    esperado.identificacao.nome = esperado.identificacao.nome.trim().to_owned();
    if lido.perfil != esperado {
        return Err(motivo_do_json("o perfil mudaria ao ser lido de volta"));
    }
    Ok(texto)
}
