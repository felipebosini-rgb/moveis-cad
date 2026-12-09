//! O diário de uma operação em andamento: `<pasta>/.instalador-diario.json`.
//!
//! Cada passo destrutivo é gravado no diário (com `sync_all`) **antes** de acontecer. Se o
//! processo morrer no meio, a próxima execução lê o diário e desfaz os passos na ordem inversa
//! (ver [`desfazer`] e `recuperar_se_preciso`). Desfazer é idempotente: um passo registrado que
//! não chegou a acontecer não faz nada.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erro::{Codigo, Erro, Resultado};
use crate::local::Escopo;
use crate::sistema::{PROGID, RegistroPrograma, Sistema};

/// Nome do diário, dentro da pasta de instalação.
pub const NOME_DIARIO: &str = ".instalador-diario.json";
/// Pasta das cópias de segurança (arquivos trocados ou removidos).
pub const PASTA_ANTERIOR: &str = ".instalador-anterior";
/// Pasta de preparação (arquivos extraídos e conferidos, antes de irem para o lugar).
pub const PASTA_NOVO: &str = ".instalador-novo";

/// Formato do diário.
pub const FORMATO_DIARIO: u32 = 1;

/// Um passo registrado. Os caminhos são absolutos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Passo {
    /// Uma pasta criada pelo instalador (desfazer: remover, se ficou vazia).
    CriarPasta { caminho: PathBuf },
    /// Um arquivo criado pelo instalador (desfazer: remover).
    Criar { caminho: PathBuf },
    /// Um arquivo movido (desfazer: mover de volta, se só o `para` existe).
    Mover { de: PathBuf, para: PathBuf },
    /// A entrada em "Programas e Recursos" antes do passo (desfazer: gravar de novo ou apagar).
    Registro {
        escopo: Escopo,
        anterior: Option<RegistroPrograma>,
    },
    /// O valor de `.axarq` antes do passo (desfazer: restaurar).
    Associacao {
        escopo: Escopo,
        programa: PathBuf,
        anterior: Option<String>,
    },
    /// Um atalho criado (desfazer: remover).
    Atalho { caminho: PathBuf },
}

/// O diário inteiro. `confirmada` vira `true` quando a operação deu certo: daí em diante só falta
/// apagar as cópias de segurança, nunca desfazer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diario {
    pub formato: u32,
    pub operacao: String,
    pub pasta: PathBuf,
    pub confirmada: bool,
    pub passos: Vec<Passo>,
}

impl Diario {
    /// Um diário novo, sem passos.
    pub fn novo(operacao: &str, pasta: &Path) -> Self {
        Diario {
            formato: FORMATO_DIARIO,
            operacao: operacao.to_string(),
            pasta: pasta.to_path_buf(),
            confirmada: false,
            passos: Vec::new(),
        }
    }
}

/// O caminho do diário de uma pasta.
pub fn caminho_do_diario(pasta: &Path) -> PathBuf {
    pasta.join(NOME_DIARIO)
}

/// Lê o diário de uma pasta, se houver. Diário ilegível é erro: sem ele não há como desfazer,
/// então nada mais é tocado.
pub fn ler(pasta: &Path) -> Resultado<Option<Diario>> {
    let caminho = caminho_do_diario(pasta);
    if !caminho.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
    serde_json::from_slice(&bytes).map(Some).map_err(|e| {
        Erro::new(
            Codigo::Recuperacao,
            format!("O diário de uma operação interrompida está ilegível ({e}). Nada foi mexido."),
        )
        .em(&caminho)
    })
}

/// O caminho do temporário usado para gravar o diário com segurança.
fn caminho_do_temporario(pasta: &Path) -> PathBuf {
    pasta.join(format!("{NOME_DIARIO}.tmp"))
}

/// Apaga o temporário do diário, se sobrou de uma gravação interrompida (queda de energia). Ele
/// nunca é o diário de verdade: o que vale é o diário que já existia, ou nenhum.
pub fn apagar_temporario(pasta: &Path) -> Resultado<()> {
    let caminho = caminho_do_temporario(pasta);
    match fs::remove_file(&caminho) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Erro::arquivo(&caminho, &e)),
    }
}

/// Grava o diário de forma atômica: escreve num temporário, sincroniza e troca de nome. Cria a
/// pasta se ela não existir (o passo `CriarPasta` que a criou já está no diário).
pub fn gravar(diario: &Diario) -> Resultado<()> {
    let pasta = &diario.pasta;
    if !pasta.exists() {
        fs::create_dir_all(pasta).map_err(|e| Erro::arquivo(pasta, &e))?;
    }
    let final_ = caminho_do_diario(pasta);
    let temporario = caminho_do_temporario(pasta);
    let bytes = serde_json::to_vec_pretty(diario).expect("o diário sempre serializa");
    let mut arquivo = File::create(&temporario).map_err(|e| Erro::arquivo(&temporario, &e))?;
    arquivo
        .write_all(&bytes)
        .and_then(|_| arquivo.sync_all())
        .map_err(|e| Erro::arquivo(&temporario, &e))?;
    drop(arquivo);
    fs::rename(&temporario, &final_).map_err(|e| Erro::arquivo(&final_, &e))
}

/// Apaga o diário (o último passo de uma operação, sucesso ou desfeita).
pub fn apagar(pasta: &Path) -> Resultado<()> {
    let caminho = caminho_do_diario(pasta);
    match fs::remove_file(&caminho) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Erro::arquivo(&caminho, &e)),
    }
}

fn remover_arquivo(caminho: &Path) -> Resultado<()> {
    if caminho.is_file() {
        fs::remove_file(caminho).map_err(|e| Erro::arquivo(caminho, &e))?;
    } else if caminho.exists() {
        return Err(Erro::new(
            Codigo::Recuperacao,
            "Ao desfazer, encontrei uma pasta onde o instalador tinha criado um arquivo. Nada foi apagado.",
        )
        .em(caminho));
    }
    Ok(())
}

/// Desfaz os passos do diário, na ordem inversa. Devolve as pastas criadas pelo instalador, da
/// mais funda para a mais rasa: elas só saem depois que o diário for apagado, e só se estiverem
/// vazias (o que o usuário pôs lá dentro fica).
pub fn desfazer(diario: &Diario, sistema: &dyn Sistema) -> Resultado<Vec<PathBuf>> {
    let mut pastas = Vec::new();
    for passo in diario.passos.iter().rev() {
        match passo {
            Passo::CriarPasta { caminho } => pastas.push(caminho.clone()),
            Passo::Criar { caminho } | Passo::Atalho { caminho } => remover_arquivo(caminho)?,
            Passo::Mover { de, para } => {
                if para.exists() && !de.exists() {
                    fs::rename(para, de).map_err(|e| Erro::arquivo(para, &e))?;
                } else if para.exists() && de.exists() {
                    return Err(Erro::new(
                        Codigo::Recuperacao,
                        "Dois arquivos com o mesmo caminho apareceram durante a operação. Não mexi em nenhum dos dois.",
                    )
                    .em(de));
                }
            }
            Passo::Registro { escopo, anterior } => match anterior {
                Some(valores) => sistema.registro_gravar(*escopo, valores).map_err(|e| {
                    Erro::windows("Não foi possível desfazer o registro do Windows.", &e)
                })?,
                None => sistema.registro_remover(*escopo).map_err(|e| {
                    Erro::windows("Não foi possível desfazer o registro do Windows.", &e)
                })?,
            },
            Passo::Associacao {
                escopo,
                programa,
                anterior,
            } => {
                if anterior.as_deref() == Some(PROGID) {
                    sistema.associacao_gravar(*escopo, programa).map_err(|e| {
                        Erro::windows("Não foi possível desfazer a associação de arquivos.", &e)
                    })?;
                } else {
                    sistema
                        .associacao_restaurar(*escopo, programa, anterior.as_deref())
                        .map_err(|e| {
                            Erro::windows("Não foi possível desfazer a associação de arquivos.", &e)
                        })?;
                }
            }
        }
    }
    Ok(pastas)
}

/// Apaga o diário e, depois, as pastas que a operação criou e que ficaram vazias.
pub fn encerrar(pasta: &Path, pastas_criadas: &[PathBuf]) -> Resultado<()> {
    apagar(pasta)?;
    for p in pastas_criadas {
        let _ = fs::remove_dir(p);
    }
    Ok(())
}
