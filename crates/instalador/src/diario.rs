//! O diário de uma operação em andamento: `<pasta>/.instalador-diario.json`.
//!
//! Cada passo destrutivo é gravado no diário (com `sync_all`) **antes** de acontecer. Se o
//! processo morrer no meio, a próxima execução lê o diário e desfaz os passos na ordem inversa
//! (ver [`desfazer`] e `recuperar_com`). Desfazer é idempotente: um passo registrado que não
//! chegou a acontecer não faz nada.
//!
//! O diário é um arquivo que pode ter sido mexido (ou ser de outra pasta). Por isso [`ler`] o
//! confere antes de devolvê-lo: formato, pasta e caminhos dentro da pasta. Diário inválido é erro,
//! e nada é desfeito por causa dele.
//!
//! A trava [`Trava`] impede duas operações ao mesmo tempo na mesma pasta.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erro::{Codigo, Erro, Resultado};
use crate::local::{self, Ambiente, Escopo};
use crate::sistema::{PROGID, RegistroPrograma, Sistema};

/// Nome do diário, dentro da pasta de instalação.
pub const NOME_DIARIO: &str = ".instalador-diario.json";
/// Pasta das cópias de segurança (arquivos trocados ou removidos).
pub const PASTA_ANTERIOR: &str = ".instalador-anterior";
/// Pasta de preparação (arquivos extraídos e conferidos, antes de irem para o lugar).
pub const PASTA_NOVO: &str = ".instalador-novo";
/// Nome da trava: existe na pasta de instalação enquanto uma operação roda nela.
pub const NOME_TRAVA: &str = ".instalador-trava";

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
    /// Um atalho criado (desfazer: remover). Só nas pastas de atalho conhecidas.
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
    /// Um diário novo, sem passos. `pasta` deve ser absoluta.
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

/// Lê o diário de uma pasta, se houver, e o confere: formato, pasta (a mesma pedida) e caminhos
/// dentro da pasta. Diário ilegível ou que não bate é erro, e nada é mexido.
pub fn ler(pasta: &Path) -> Resultado<Option<Diario>> {
    let caminho = caminho_do_diario(pasta);
    if !caminho.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
    let diario: Diario = serde_json::from_slice(&bytes).map_err(|e| {
        Erro::new(
            Codigo::Recuperacao,
            format!("O diário de uma operação interrompida está ilegível ({e}). Nada foi mexido."),
        )
        .em(&caminho)
    })?;
    conferir_diario(&diario, pasta).map_err(|motivo| {
        Erro::new(
            Codigo::Recuperacao,
            format!(
                "O diário de uma operação interrompida não é válido: {motivo}. Nada foi mexido."
            ),
        )
        .em(&caminho)
    })?;
    Ok(Some(diario))
}

/// Confere o diário lido. Não toca em nada. O motivo da recusa sai em português.
fn conferir_diario(diario: &Diario, pasta: &Path) -> std::result::Result<(), String> {
    if diario.formato != FORMATO_DIARIO {
        return Err(format!("formato {} desconhecido", diario.formato));
    }
    if !diario.pasta.is_absolute() {
        return Err("a pasta gravada não é absoluta".into());
    }
    let pedida = fs::canonicalize(pasta).map_err(|e| format!("a pasta não pôde ser lida ({e})"))?;
    let gravada = fs::canonicalize(&diario.pasta)
        .map_err(|_| "a pasta gravada no diário não existe".to_string())?;
    if pedida != gravada {
        return Err(format!("ele é de outra pasta ({})", diario.pasta.display()));
    }
    // Os atalhos do diário: as pastas que o instalador criou para eles também são passos.
    let atalhos: Vec<&Path> = diario
        .passos
        .iter()
        .filter_map(|p| match p {
            Passo::Atalho { caminho } => Some(caminho.as_path()),
            _ => None,
        })
        .collect();
    for passo in &diario.passos {
        conferir_passo(passo, &diario.pasta, &atalhos)?;
    }
    Ok(())
}

fn conferir_passo(
    passo: &Passo,
    base: &Path,
    atalhos: &[&Path],
) -> std::result::Result<(), String> {
    match passo {
        // Uma pasta criada pela instalação é a pasta de instalação, um ancestral dela (`programa`
        // para `programa\Arq`) ou um ancestral de atalho (a pasta do Menu Iniciar). Ancestral só
        // sai se estiver vazio; mesmo assim, não pode ser a raiz de uma unidade.
        Passo::CriarPasta { caminho } => {
            let ancestral = limpo(caminho)
                && caminho.parent().is_some()
                && (base.starts_with(caminho) || atalhos.iter().any(|a| a.starts_with(caminho)));
            if ancestral {
                Ok(())
            } else {
                dentro_de(caminho, base)
            }
        }
        Passo::Criar { caminho } => dentro_de(caminho, base),
        Passo::Mover { de, para } => {
            dentro_de(de, base)?;
            dentro_de(para, base)
        }
        Passo::Associacao { programa, .. } => dentro_de(programa, base),
        Passo::Atalho { caminho } => forma_de_atalho(caminho),
        Passo::Registro { .. } => Ok(()),
    }
}

/// Um caminho absoluto, sem `..` nem `.`, que fica dentro de `base`.
fn dentro_de(caminho: &Path, base: &Path) -> std::result::Result<(), String> {
    if !limpo(caminho) || !caminho.starts_with(base) {
        return Err(format!("caminho fora da pasta: {}", caminho.display()));
    }
    Ok(())
}

fn limpo(caminho: &Path) -> bool {
    caminho.is_absolute()
        && !caminho
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

/// A forma de um atalho (absoluto, `.lnk`, sem `..`). A pasta é conferida depois, com o ambiente.
fn forma_de_atalho(caminho: &Path) -> std::result::Result<(), String> {
    let lnk = caminho
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    if !limpo(caminho) || !lnk {
        return Err(format!(
            "atalho com caminho inválido: {}",
            caminho.display()
        ));
    }
    Ok(())
}

/// `true` se o caminho é exatamente um dos atalhos que o instalador cria (Menu Iniciar ou área de
/// trabalho, nos dois escopos). Qualquer outro `.lnk` é do usuário e não se apaga.
pub fn atalho_conhecido(caminho: &Path, ambiente: &Ambiente) -> bool {
    [Escopo::SoParaMim, Escopo::TodosUsuarios]
        .into_iter()
        .any(|escopo| {
            let atalhos = local::atalhos(escopo, ambiente);
            [atalhos.menu, atalhos.area_de_trabalho]
                .into_iter()
                .flatten()
                .any(|conhecido| conhecido.as_path() == caminho)
        })
}

/// Confere os atalhos do diário contra as pastas de atalho conhecidas. Chamada antes de qualquer
/// passo da recuperação.
pub fn conferir_atalhos(diario: &Diario, ambiente: &Ambiente) -> Resultado<()> {
    for passo in &diario.passos {
        if let Passo::Atalho { caminho } = passo
            && !atalho_conhecido(caminho, ambiente)
        {
            return Err(Erro::new(
                Codigo::Recuperacao,
                format!(
                    "O diário de uma operação interrompida aponta para um atalho que não é do programa ({}). Nada foi mexido.",
                    caminho.display()
                ),
            )
            .em(caminho_do_diario(&diario.pasta)));
        }
    }
    Ok(())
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
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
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
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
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

/// A trava de uma pasta: existe enquanto uma operação roda nela, e impede outra ao mesmo tempo.
///
/// Regra: a trava é criada com `create_new`; se o arquivo já existe, a operação para com a
/// mensagem "outra instalação em andamento", e nada é tocado. A trava sai no `Drop`, então vale
/// em sucesso, erro e desfazer. Se o processo morre no meio, a trava fica, e a próxima operação
/// para com a instrução de apagar o arquivo à mão (só quando nada estiver rodando). Não há
/// remoção automática: um diário pode existir com outra operação viva segurando a trava, e
/// apagá-la nessa hora deixaria as duas mexerem na mesma pasta.
#[derive(Debug)]
pub struct Trava {
    caminho: PathBuf,
}

impl Trava {
    /// Toma a trava da pasta (que precisa existir). O conteúdo é o PID, só para diagnóstico.
    pub fn tomar(pasta: &Path) -> Resultado<Trava> {
        let caminho = pasta.join(NOME_TRAVA);
        let mut arquivo = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&caminho)
            .map_err(|e| {
                if e.kind() == ErrorKind::AlreadyExists {
                    Erro::new(
                        Codigo::PastaOcupada,
                        "Outra instalação do Axiordos Arq está em andamento nesta pasta. Espere ela terminar e tente de novo. Se nenhuma estiver aberta (o instalador foi fechado à força ou o computador travou), apague o arquivo .instalador-trava dentro da pasta e tente de novo.",
                    )
                    .em(pasta)
                } else {
                    Erro::arquivo(&caminho, &e)
                }
            })?;
        // Construída antes de escrever: se a escrita falhar, o `Drop` apaga o arquivo criado.
        let trava = Trava {
            caminho: caminho.clone(),
        };
        writeln!(arquivo, "{}", std::process::id()).map_err(|e| Erro::arquivo(&caminho, &e))?;
        Ok(trava)
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.caminho);
    }
}

/// `true` se a pasta não tem nada além da trava (ou está vazia).
pub fn so_tem_a_trava(pasta: &Path) -> Resultado<bool> {
    let entradas = fs::read_dir(pasta).map_err(|e| Erro::arquivo(pasta, &e))?;
    for entrada in entradas {
        let entrada = entrada.map_err(|e| Erro::arquivo(pasta, &e))?;
        if entrada.file_name() != NOME_TRAVA {
            return Ok(false);
        }
    }
    Ok(true)
}
