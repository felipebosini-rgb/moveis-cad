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

/// Um perfil lido de um arquivo, já conferido, e o que dizer dele.
#[derive(Clone, Debug, PartialEq)]
pub struct PerfilDoArquivo {
    /// Sem a marca de teste (ver o módulo).
    pub perfil: Perfil,
    /// O arquivo trazia uma marca de teste, que não entrou.
    pub tinha_marca: bool,
    /// O que o autoteste da máquina não soube julgar.
    pub avisos_da_maquina: Vec<String>,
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
    let limpo: String = motivo
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    ErroDoArquivoDePerfil::Json(cortar(&limpo))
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
    let primeiros = problemas.into_iter().take(PROBLEMAS_MAXIMO).collect();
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

/// Caracteres que não se veem ou mudam a direção do texto. Um nome com um deles parece igual a outro, e
/// seria tomado por um nome livre.
fn e_invisivel(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Um texto do arquivo: o tamanho em caracteres, e as duas conferências, uma mensagem cada.
fn texto_ate(erros: &mut Vec<ErroPerfil>, campo: &str, texto: &str, maximo: usize, quebra: bool) {
    let tamanho = texto.chars().count();
    if tamanho > maximo {
        erros.push(problema(
            campo,
            format!("tem {tamanho} caracteres, e o limite é {maximo}"),
        ));
    }
    if texto.chars().any(|c| e_de_controle(c, quebra)) {
        erros.push(problema(campo, "tem caractere de controle"));
    }
    invisivel_em(erros, campo, texto);
}

/// Só a conferência de caractere invisível. Os pontos de `conferir_no_destino` já têm a de controle em
/// `validar`, então não se repete aqui.
fn invisivel_em(erros: &mut Vec<ErroPerfil>, campo: &str, texto: &str) {
    if texto.chars().any(e_invisivel) {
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
        false,
    );
    if let Some(sistema) = &identificacao.sistema_codigo_externo {
        texto_ate(
            &mut erros,
            "identificacao.sistema_codigo_externo",
            sistema,
            NOME_MAXIMO,
            false,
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
                false,
            );
            if let Some(texto) = &coluna.texto {
                texto_ate(
                    &mut erros,
                    &format!("lista.colunas[{i}].texto"),
                    texto,
                    TEXTO_DA_COLUNA_MAXIMO,
                    false,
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
            false,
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
            false,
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
        false,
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
            false,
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
                    false,
                );
            }
        }
        if let Some(observacoes) = &ficha.observacoes {
            texto_ate(
                &mut erros,
                "ficha_da_maquina.observacoes",
                observacoes,
                arquivo_de_maquina::OBSERVACOES_MAXIMO,
                true,
            );
        }
    }

    // Com mais de 20 pontos, `validar` já aponta a quantidade e não há o que percorrer.
    if perfil.conferir_no_destino.len() <= PONTOS_PARA_CONFERIR_MAXIMO {
        for (i, ponto) in perfil.conferir_no_destino.iter().enumerate() {
            invisivel_em(&mut erros, &format!("conferir_no_destino[{i}]"), ponto);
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

    // Sem `corte` ou sem `gcode` não há G-code a testar: vale só a validação acima.
    let mut avisos_da_maquina = Vec::new();
    let com_teste = perfil
        .maquina
        .as_ref()
        .is_some_and(|m| m.corte.is_some() && m.gcode.is_some());
    if com_teste {
        let texto = arquivo_da_maquina(&perfil).map_err(|e| match e {
            ErroAoSalvar::NaoSeriaAceito(erro) => ErroDoArquivoDePerfil::Maquina(erro.to_string()),
            outro => ErroDoArquivoDePerfil::Maquina(outro.to_string()),
        })?;
        let lido = ler_arquivo_de_maquina(texto.as_bytes())
            .map_err(|e| ErroDoArquivoDePerfil::Maquina(e.to_string()))?;
        avisos_da_maquina = lido.avisos;
    }

    Ok(PerfilDoArquivo {
        perfil,
        tinha_marca,
        avisos_da_maquina,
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
    ler_arquivo_de_perfil(texto.as_bytes())?;
    Ok(texto)
}
