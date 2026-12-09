//! O diário de uma operação em andamento: `<pasta>/.instalador-diario.json`.
//!
//! Cada passo destrutivo é gravado no diário (com sincronização) **antes** de acontecer. Se o
//! processo morrer no meio, a próxima execução lê o diário e desfaz os passos na ordem inversa
//! (ver [`desfazer`] e `recuperar_com`). Desfazer é idempotente: um passo registrado que não
//! chegou a acontecer não faz nada.
//!
//! O diário é um arquivo que pode ter sido mexido (ou ser de outra pasta). Por isso [`ler`] o
//! confere antes de devolvê-lo, com o ambiente deste computador (regras na função `conferir_diario`).
//! Diário inválido é erro, e nada é desfeito por causa dele.
//!
//! A trava [`Trava`] impede duas operações ao mesmo tempo na mesma pasta.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erro::{Codigo, Erro, Resultado};
use crate::local::{self, Ambiente, Escopo};
use crate::sistema::{EstadoAssociacao, RegistroPrograma, Sistema};
use crate::transacao::{conferir_sem_links, e_link};

/// Nome do diário, dentro da pasta de instalação.
pub const NOME_DIARIO: &str = ".instalador-diario.json";
/// Pasta das cópias de segurança (arquivos trocados ou removidos).
pub const PASTA_ANTERIOR: &str = ".instalador-anterior";
/// Pasta de preparação (arquivos extraídos e conferidos, antes de irem para o lugar).
pub const PASTA_NOVO: &str = ".instalador-novo";
/// Nome da trava: existe na pasta de instalação enquanto uma operação roda nela.
pub const NOME_TRAVA: &str = ".instalador-trava";

/// Formato do diário. A versão 2 guarda o estado completo da associação (ver [`Passo::Associacao`]);
/// diário de formato antigo é recusado (o PR ainda não foi publicado).
pub const FORMATO_DIARIO: u32 = 2;

/// Um passo registrado. Os caminhos são absolutos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Passo {
    /// Uma pasta criada pelo instalador (desfazer: remover, se ficou vazia). Pode ser a pasta de
    /// instalação, um ancestral dela ou um ancestral de um atalho.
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
    /// A associação de `.axarq` antes do passo, com o valor da extensão e o ProgID inteiro
    /// (desfazer: restaurar exatamente o que era).
    Associacao {
        escopo: Escopo,
        anterior: EstadoAssociacao,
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

/// Lê o diário de uma pasta, se houver, e o confere (ver [`conferir_diario`]). Diário ilegível ou
/// que não bate é erro, e nada é mexido.
pub fn ler(pasta: &Path, ambiente: &Ambiente) -> Resultado<Option<Diario>> {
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
    conferir_diario(&diario, pasta, ambiente).map_err(|motivo| {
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
///
/// Regras: formato conhecido; pasta gravada absoluta e igual à pedida; cada passo dentro da pasta
/// (`Criar`, `Mover`, `CriarPasta`), ou um ancestral da pasta ou de um atalho conhecido (para
/// `CriarPasta`); e cada `Atalho` é exatamente um dos atalhos conhecidos do programa.
fn conferir_diario(
    diario: &Diario,
    pasta: &Path,
    ambiente: &Ambiente,
) -> std::result::Result<(), String> {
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
    let conhecidos = atalhos_conhecidos(ambiente);
    diario
        .passos
        .iter()
        .try_for_each(|passo| conferir_passo(passo, &diario.pasta, &conhecidos))
}

fn conferir_passo(
    passo: &Passo,
    base: &Path,
    conhecidos: &[PathBuf],
) -> std::result::Result<(), String> {
    match passo {
        // Uma pasta criada pela instalação é a pasta de instalação, um ancestral dela (`programa`
        // para `programa\Arq`) ou um ancestral de atalho (a pasta do Menu Iniciar). Os ancestrais
        // de atalho vêm do ambiente, e não do diário: a pasta é gravada antes do atalho. Ancestral só
        // sai se estiver vazio; mesmo assim, não pode ser a raiz de uma unidade.
        Passo::CriarPasta { caminho } => {
            let ancestral = limpo(caminho)
                && caminho.parent().is_some()
                && (base.starts_with(caminho) || conhecidos.iter().any(|c| c.starts_with(caminho)));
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
        Passo::Associacao { .. } | Passo::Registro { .. } => Ok(()),
        Passo::Atalho { caminho } => {
            let lnk = caminho
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
            if limpo(caminho) && lnk && conhecidos.contains(caminho) {
                Ok(())
            } else {
                Err(format!(
                    "atalho que não é do programa: {}",
                    caminho.display()
                ))
            }
        }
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

/// Os atalhos que o instalador pode criar neste computador: o do Menu Iniciar e o da área de
/// trabalho, nos dois escopos. É a lista contra a qual se confere cada atalho de diário ou de registro.
pub fn atalhos_conhecidos(ambiente: &Ambiente) -> Vec<PathBuf> {
    let mut lista = Vec::new();
    for escopo in [Escopo::SoParaMim, Escopo::TodosUsuarios] {
        let atalhos = local::atalhos(escopo, ambiente);
        lista.extend(atalhos.menu);
        lista.extend(atalhos.area_de_trabalho);
    }
    lista
}

/// `true` se o caminho é exatamente um dos atalhos que o instalador cria. Qualquer outro `.lnk`
/// é do usuário e não se apaga.
pub fn atalho_conhecido(caminho: &Path, ambiente: &Ambiente) -> bool {
    atalhos_conhecidos(ambiente).iter().any(|c| c == caminho)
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

/// Grava o diário de forma atômica: escreve num temporário, sincroniza e troca de nome (com a troca
/// também sincronizada, ver [`trocar_nome`]). Cria a pasta se ela não existir (o passo `CriarPasta`
/// que a criou já está no diário).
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
    trocar_nome(&temporario, &final_).map_err(|e| Erro::arquivo(&final_, &e))
}

/// Troca o nome do temporário pelo diário, de forma que a troca sobreviva a uma queda de energia.
/// No Linux, sincroniza a pasta depois do `rename`. No Windows, `MoveFileExW` com
/// `MOVEFILE_WRITE_THROUGH` (a troca só volta ao chamador quando está no disco).
#[cfg(not(windows))]
fn trocar_nome(de: &Path, para: &Path) -> io::Result<()> {
    fs::rename(de, para)?;
    let pasta = para.parent().unwrap_or(Path::new("."));
    File::open(pasta)?.sync_all()
}

#[cfg(windows)]
fn trocar_nome(de: &Path, para: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let origem: Vec<u16> = de
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let destino: Vec<u16> = para
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: as duas cadeias terminam em NUL e continuam vivas durante a chamada.
    let ok = unsafe {
        MoveFileExW(
            origem.as_ptr(),
            destino.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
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

/// Apaga um arquivo criado pela operação, dentro da pasta. Um link no caminho recusa (nada apagado).
fn remover_arquivo(pasta: &Path, caminho: &Path) -> Resultado<()> {
    conferir_sem_links(pasta, caminho)?;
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

/// Apaga um atalho criado pelo instalador. Só se for um arquivo comum (sem link) e ainda estiver
/// onde o instalador o criou.
fn remover_atalho(caminho: &Path) -> Resultado<()> {
    match fs::symlink_metadata(caminho) {
        Ok(meta) if meta.is_file() && !e_link(&meta) => {
            fs::remove_file(caminho).map_err(|e| Erro::arquivo(caminho, &e))
        }
        Ok(_) => Err(Erro::new(
            Codigo::Recuperacao,
            "Ao desfazer, o atalho não é mais um arquivo comum. Nada foi apagado.",
        )
        .em(caminho)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Erro::arquivo(caminho, &e)),
    }
}

/// Desfaz os passos do diário, na ordem inversa. Devolve as pastas criadas pelo instalador, da
/// mais funda para a mais rasa: elas só saem depois que o diário for apagado, e só se estiverem
/// vazias (o que o usuário pôs lá dentro fica). Antes de apagar ou mover, confere que nenhum
/// caminho passa por link.
pub fn desfazer(diario: &Diario, sistema: &dyn Sistema) -> Resultado<Vec<PathBuf>> {
    let pasta = diario.pasta.as_path();
    let mut pastas = Vec::new();
    for passo in diario.passos.iter().rev() {
        match passo {
            Passo::CriarPasta { caminho } => pastas.push(caminho.clone()),
            Passo::Criar { caminho } => remover_arquivo(pasta, caminho)?,
            Passo::Atalho { caminho } => remover_atalho(caminho)?,
            Passo::Mover { de, para } => {
                conferir_sem_links(pasta, de)?;
                conferir_sem_links(pasta, para)?;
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
            Passo::Associacao { escopo, anterior } => sistema
                .associacao_restaurar_estado(*escopo, anterior)
                .map_err(|e| {
                    Erro::windows("Não foi possível desfazer a associação de arquivos.", &e)
                })?,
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
/// Regras (decisão da revisão, item I5):
/// - A trava é criada com `create_new`. Se o arquivo já existe, a operação para com a mensagem
///   "outra instalação em andamento", e nada é tocado (nem a trava de quem está rodando).
/// - A trava sai no `Drop`, então vale em sucesso, em erro, em desfazer e em morte simulada.
/// - A recuperação de diário não remove a trava: ela roda já com a trava da própria operação.
/// - Trava de operação que morreu (sem `Drop`) NÃO é removida automaticamente. Sem um bloqueio do
///   sistema operacional não há como saber se outro processo ainda está vivo, e duas remoções
///   concorrentes deixariam duas operações mexendo na mesma pasta. O usuário apaga o arquivo
///   `.instalador-trava` quando nenhum instalador estiver aberto (a mensagem diz isso).
/// - Ficou em aberto: a regra "trava sem diário mais velha que X é velha" (sugerida na revisão) só
///   é segura com um bloqueio real do sistema (`LockFileEx`), a ser decidido no PR 2.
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
