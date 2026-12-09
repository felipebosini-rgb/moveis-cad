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

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::erro::{Codigo, Erro, Resultado};
use crate::local::{self, Ambiente, Escopo};
use crate::pacote::e_projeto;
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
/// `CriarPasta`); e cada `Atalho` é exatamente um dos atalhos conhecidos do programa. Diário de
/// "Todos os usuários" (ver [`e_de_todos_usuarios`]): a pasta fica em Arquivos de Programas e os
/// atalhos conferidos são só os públicos.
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
    // Diário de "Todos os usuários": a pasta tem de estar em Arquivos de Programas (I3) e os
    // atalhos conferidos são só os públicos (I2). Assim a recuperação não depende de APPDATA ou
    // USERPROFILE, que podem ser de outra conta (UAC com outro administrador).
    let todos = e_de_todos_usuarios(diario, ambiente);
    if todos && !local::dentro_de_arquivos_de_programas(&diario.pasta, ambiente) {
        return Err(format!(
            "é de uma instalação para todos os usuários, fora de Arquivos de Programas ({})",
            diario.pasta.display()
        ));
    }
    let conhecidos = if todos {
        atalhos_publicos(ambiente)
    } else {
        atalhos_conhecidos(ambiente)
    };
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
    // Um projeto `.axarq` do usuário nunca é criado, movido nem apagado pela recuperação.
    let projeto = match passo {
        Passo::CriarPasta { caminho } | Passo::Criar { caminho } | Passo::Atalho { caminho } => {
            e_caminho_de_projeto(caminho)
        }
        Passo::Mover { de, para } => e_caminho_de_projeto(de) || e_caminho_de_projeto(para),
        Passo::Associacao { .. } | Passo::Registro { .. } => false,
    };
    if projeto {
        return Err("aponta para um projeto .axarq do usuário".into());
    }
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

/// `true` se o nome do caminho é de um projeto `.axarq` (sem diferenciar maiúsculas). Ver
/// `pacote::e_projeto`.
fn e_caminho_de_projeto(caminho: &Path) -> bool {
    caminho
        .file_name()
        .is_some_and(|n| e_projeto(&n.to_string_lossy()))
}

/// Recusa (sem tocar em nada) se o caminho for de um projeto `.axarq`.
pub(crate) fn conferir_nao_e_projeto(caminho: &Path) -> Resultado<()> {
    if e_caminho_de_projeto(caminho) {
        return Err(Erro::new(
            Codigo::ArquivoDoUsuario,
            "Projeto .axarq do usuário: a operação não mexe nele. Nada foi apagado.",
        )
        .em(caminho));
    }
    Ok(())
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

/// `true` se o diário é de uma instalação para todos os usuários. O diário não grava o escopo, então
/// ele vem dos passos: um registro ou associação de "Todos os usuários", ou um atalho público. Como a
/// instalação grava o registro antes de qualquer atalho, o marcador existe sempre que há atalho.
/// Limite: um diário parado antes do registro não tem marcador e vale como "só para mim".
pub fn e_de_todos_usuarios(diario: &Diario, ambiente: &Ambiente) -> bool {
    let publicos = atalhos_publicos(ambiente);
    diario.passos.iter().any(|passo| match passo {
        Passo::Registro { escopo, .. } | Passo::Associacao { escopo, .. } => {
            *escopo == Escopo::TodosUsuarios
        }
        Passo::Atalho { caminho } => publicos.contains(caminho),
        Passo::CriarPasta { .. } | Passo::Criar { .. } | Passo::Mover { .. } => false,
    })
}

/// Os atalhos de todos os usuários (`%ProgramData%` e `%PUBLIC%`). Não dependem de APPDATA nem de
/// USERPROFILE.
pub fn atalhos_publicos(ambiente: &Ambiente) -> Vec<PathBuf> {
    let atalhos = local::atalhos(Escopo::TodosUsuarios, ambiente);
    atalhos
        .menu
        .into_iter()
        .chain(atalhos.area_de_trabalho)
        .collect()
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
    conferir_nao_e_projeto(caminho)?;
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
            Passo::CriarPasta { caminho } => {
                conferir_nao_e_projeto(caminho)?;
                pastas.push(caminho.clone());
            }
            Passo::Criar { caminho } => remover_arquivo(pasta, caminho)?,
            Passo::Atalho { caminho } => remover_atalho(caminho)?,
            Passo::Mover { de, para } => {
                conferir_nao_e_projeto(de)?;
                conferir_nao_e_projeto(para)?;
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

/// Quantas vezes a trava é tentada antes de dizer "outra instalação em andamento".
const TENTATIVAS_DA_TRAVA: u32 = 10;
/// Espera entre duas tentativas. Umas 10 tentativas de 200 ms cobrem o tempo que o sistema leva para
/// soltar o bloqueio de um processo que morreu.
const ESPERA_DA_TRAVA: Duration = Duration::from_millis(200);

/// A trava de uma pasta: um bloqueio do sistema operacional (`File::try_lock`, `flock` no Unix e
/// `LockFileEx` no Windows) que vale enquanto a operação roda. O arquivo `.instalador-trava` fica
/// na pasta, mas o que conta é o bloqueio: o sistema o solta quando o processo morre, então uma
/// trava órfã (arquivo sem bloqueio) não atrapalha a recuperação nem a operação seguinte.
///
/// - Outra operação viva segurando o bloqueio faz a tomada falhar com "outra instalação em andamento"
///   (depois de algumas tentativas), e nada é tocado.
/// - O `Drop` apaga o arquivo ainda segurando o bloqueio, desde que ele seja o mesmo arquivo que
///   foi aberto (no Unix, pelo `dev` e `ino`), para não apagar a trava de outra operação.
/// - Morte simulada (teste): [`Trava::abandonar`] solta o bloqueio e deixa o arquivo no disco, como
///   uma morte de verdade.
#[derive(Debug)]
pub struct Trava {
    arquivo: File,
    caminho: PathBuf,
    apagar_ao_sair: bool,
}

impl Trava {
    /// Toma a trava da pasta (que precisa existir). Espera um pouco se outra operação a segura.
    pub fn tomar(pasta: &Path) -> Resultado<Trava> {
        let caminho = pasta.join(NOME_TRAVA);
        for tentativa in 1..=TENTATIVAS_DA_TRAVA {
            // Sem `create_new`: um arquivo velho, sem bloqueio, não atrapalha.
            let arquivo = abrir_trava(&caminho)?;
            match arquivo.try_lock() {
                Ok(()) if mesmo_arquivo(&arquivo, &caminho) => {
                    return Ok(Trava {
                        arquivo,
                        caminho,
                        apagar_ao_sair: true,
                    });
                }
                // Quem tinha o bloqueio saiu e apagou o arquivo: a próxima volta abre o novo.
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => {
                    if tentativa < TENTATIVAS_DA_TRAVA {
                        sleep(ESPERA_DA_TRAVA);
                    }
                }
                Err(TryLockError::Error(e)) => return Err(Erro::arquivo(&caminho, &e)),
            }
        }
        Err(Erro::new(
            Codigo::PastaOcupada,
            "Outra instalação do Axiordos Arq está em andamento nesta pasta. Espere ela terminar e tente de novo.",
        )
        .em(pasta))
    }

    /// Solta a trava como faz uma morte do processo: o bloqueio sai e o arquivo fica no disco.
    /// Só a morte simulada (o teste de injeção) usa.
    pub(crate) fn abandonar(mut self) {
        self.apagar_ao_sair = false;
    }
}

/// Abre (ou cria) o arquivo da trava. No Windows, o compartilhamento de exclusão é permitido para
/// que o arquivo possa ser apagado enquanto está aberto (o Drop apaga ainda segurando o bloqueio).
fn abrir_trava(caminho: &Path) -> Resultado<File> {
    let mut opcoes = OpenOptions::new();
    opcoes.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        opcoes.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE);
    }
    opcoes.open(caminho).map_err(|e| Erro::arquivo(caminho, &e))
}

/// `true` se o arquivo aberto é o que está no caminho agora. Sem isso, a trava de quem saiu e apagou
/// o arquivo poderia ser apagada por outra operação. No Windows, o `Drop` só apaga.
#[cfg(unix)]
fn mesmo_arquivo(arquivo: &File, caminho: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (arquivo.metadata(), fs::symlink_metadata(caminho)) {
        (Ok(aberto), Ok(no_caminho)) => {
            aberto.dev() == no_caminho.dev() && aberto.ino() == no_caminho.ino()
        }
        _ => false,
    }
}

#[cfg(not(unix))]
fn mesmo_arquivo(_arquivo: &File, _caminho: &Path) -> bool {
    true
}

impl Drop for Trava {
    // Apaga ENQUANTO ainda segura o bloqueio; o bloqueio sai quando `arquivo` fecha logo depois.
    fn drop(&mut self) {
        if self.apagar_ao_sair && mesmo_arquivo(&self.arquivo, &self.caminho) {
            let _ = fs::remove_file(&self.caminho);
        }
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

#[cfg(test)]
mod testes {
    use super::*;
    use crate::sistema::SistemaEmMemoria;
    use crate::transacao::recuperar_com;
    use tempfile::TempDir;

    /// Um ambiente de outra conta: sem APPDATA nem USERPROFILE, só as pastas comuns (e, se
    /// `com_appdata`, o APPDATA de quem fala). `ProgramFiles` fica em `base`.
    fn ambiente(base: &Path, com_appdata: bool) -> Ambiente {
        let pf = base.join("Program Files").to_string_lossy().into_owned();
        let pd = base.join("ProgramData").to_string_lossy().into_owned();
        let publico = base.join("Public").to_string_lossy().into_owned();
        let appdata = base.join("appdata").to_string_lossy().into_owned();
        let mut pares = vec![
            ("ProgramFiles", pf.as_str()),
            ("ProgramData", pd.as_str()),
            ("PUBLIC", publico.as_str()),
        ];
        if com_appdata {
            pares.push(("APPDATA", appdata.as_str()));
        }
        Ambiente::de(&pares)
    }

    fn diario_de(pasta: &Path, passos: Vec<Passo>) -> Diario {
        let mut d = Diario::novo("instalar", pasta);
        d.passos = passos;
        d
    }

    fn registro_todos() -> Passo {
        Passo::Registro {
            escopo: Escopo::TodosUsuarios,
            anterior: None,
        }
    }

    #[test]
    fn todos_usuarios_le_o_diario_so_com_os_atalhos_publicos() {
        let dir = TempDir::new().unwrap();
        let amb = ambiente(dir.path(), false);
        let pasta = dir
            .path()
            .join("Program Files")
            .join("Axiordos")
            .join("Arq");
        fs::create_dir_all(&pasta).unwrap();
        let menu = local::atalhos(Escopo::TodosUsuarios, &amb).menu.unwrap();
        let d = diario_de(
            &pasta,
            vec![
                registro_todos(),
                Passo::CriarPasta {
                    caminho: pasta.clone(),
                },
                Passo::Atalho {
                    caminho: menu.clone(),
                },
            ],
        );
        gravar(&d).unwrap();
        assert!(e_de_todos_usuarios(&d, &amb));
        let lido = ler(&pasta, &amb).unwrap().expect("o diário gravado");
        assert_eq!(lido, d);
        assert!(atalhos_publicos(&amb).contains(&menu));
    }

    #[test]
    fn todos_usuarios_recusa_atalho_do_usuario_mesmo_com_appdata() {
        let dir = TempDir::new().unwrap();
        let amb = ambiente(dir.path(), true);
        let pasta = dir
            .path()
            .join("Program Files")
            .join("Axiordos")
            .join("Arq");
        fs::create_dir_all(&pasta).unwrap();
        let do_usuario = local::atalhos(Escopo::SoParaMim, &amb).menu.unwrap();
        let d = diario_de(
            &pasta,
            vec![
                registro_todos(),
                Passo::Atalho {
                    caminho: do_usuario,
                },
            ],
        );
        gravar(&d).unwrap();
        let e = ler(&pasta, &amb).unwrap_err();
        assert_eq!(e.codigo, Codigo::Recuperacao);
    }

    #[test]
    fn todos_usuarios_recusa_pasta_fora_de_arquivos_de_programas() {
        let dir = TempDir::new().unwrap();
        let amb = ambiente(dir.path(), false);
        let pasta = dir.path().join("dados").join("Arq");
        fs::create_dir_all(&pasta).unwrap();
        let d = diario_de(&pasta, vec![registro_todos()]);
        gravar(&d).unwrap();
        assert_eq!(ler(&pasta, &amb).unwrap_err().codigo, Codigo::Recuperacao);

        // Só para mim não tem essa regra: o mesmo diário numa pasta comum é lido.
        let so_para_mim = diario_de(
            &pasta,
            vec![Passo::Registro {
                escopo: Escopo::SoParaMim,
                anterior: None,
            }],
        );
        gravar(&so_para_mim).unwrap();
        assert!(ler(&pasta, &amb).unwrap().is_some());
    }

    #[test]
    fn recuperacao_recusada_nao_apaga_arquivo_do_usuario() {
        let dir = TempDir::new().unwrap();
        let amb = ambiente(dir.path(), false);
        let pasta = dir.path().join("dados").join("Arq");
        fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("arquivo.txt");
        fs::write(&arquivo, "do usuário").unwrap();
        let d = diario_de(
            &pasta,
            vec![
                registro_todos(),
                Passo::Criar {
                    caminho: arquivo.clone(),
                },
            ],
        );
        gravar(&d).unwrap();
        let sistema = SistemaEmMemoria::default();
        assert!(recuperar_com(&pasta, &sistema, &amb).is_err());
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "do usuário");
    }
}
