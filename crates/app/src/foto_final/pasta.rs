//! A pasta temporária de cada foto: nome único, só do usuário, apagada em todo caminho. Fica na pasta
//! de cache do usuário (`AxiordosArq/foto-final`), com o prefixo `foto-`, e usa a
//! mesma trava do sistema: pasta sem bloqueio é sobra de queda, pasta bloqueada é de um programa vivo.
//!
//! Diferente da leitura, a pasta da foto tem o JSON, o GLB e as texturas, com nomes que variam. Por isso a
//! apagada é a árvore inteira (`remove_dir_all`, que não segue ligação). A limpeza de sobras só mexe em
//! pasta com o prefixo, com a trava solta, e também não segue ligação.

use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::hash::BuildHasher;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const PREFIXO: &str = "foto-";
/// O arquivo do bloqueio de quem está fazendo a foto.
const TRAVA: &str = "trava";
const DIGITOS_DO_NOME: usize = 32;
/// Quantos nomes se tentam. Um nome só falha se já existe ou se outra instância o limpou ao nascer.
const TENTATIVAS_DE_CRIAR: usize = 20;
/// No Windows, um antivírus pode segurar por instantes um arquivo recém-fechado.
const TENTATIVAS_DE_APAGAR: usize = 10;
const ESPERA_PARA_APAGAR: Duration = Duration::from_millis(50);

/// A pasta de uma foto. No `Drop`, a árvore inteira é apagada.
#[derive(Debug)]
pub struct PastaDaFoto {
    caminho: PathBuf,
    /// O bloqueio de quem está fazendo a foto. `None` só no fim do `Drop`.
    trava: Option<File>,
}

impl PastaDaFoto {
    /// Cria uma pasta nova dentro de `base` (criada se faltar) e a bloqueia.
    pub fn criar(base: &Path) -> io::Result<Self> {
        so_do_usuario(DirBuilder::new().recursive(true)).create(base)?;
        for _ in 0..TENTATIVAS_DE_CRIAR {
            let caminho = base.join(nome_novo());
            // Sem `recursive`, criar falha se o nome já existe, mesmo que seja uma ligação.
            match so_do_usuario(&mut DirBuilder::new()).create(&caminho) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                outro => outro?,
            }
            if let Some(trava) = tomar_a_trava(&caminho)? {
                return Ok(Self {
                    caminho,
                    trava: Some(trava),
                });
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "nenhum nome livre para a pasta da foto",
        ))
    }

    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    pub fn arquivo(&self, nome: &str) -> PathBuf {
        self.caminho.join(nome)
    }
}

impl Drop for PastaDaFoto {
    fn drop(&mut self) {
        // A trava sai antes: no Windows, a pasta com um arquivo aberto não se apaga.
        self.trava = None;
        for _ in 0..TENTATIVAS_DE_APAGAR {
            if apagar_arvore(&self.caminho).is_ok() {
                return;
            }
            std::thread::sleep(ESPERA_PARA_APAGAR);
        }
        // Não deu: a próxima abertura do programa limpa a sobra.
    }
}

/// Permissão só do dono, no Unix. No Windows a pasta herda a da pasta do usuário.
fn so_do_usuario(construtor: &mut DirBuilder) -> &mut DirBuilder {
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(construtor, 0o700);
    construtor
}

/// Cria e bloqueia o arquivo da trava de uma pasta recém-criada. `None` se a limpeza de outra instância
/// chegou à pasta antes do bloqueio: quem cria tenta outro nome.
fn tomar_a_trava(pasta: &Path) -> io::Result<Option<File>> {
    let caminho = pasta.join(TRAVA);
    let trava = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&caminho)
    {
        // No Windows, a pasta que está sendo apagada responde "acesso negado" até sumir de vez.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            return Ok(None);
        }
        outro => outro?,
    };
    match trava.try_lock() {
        Ok(()) => Ok(fs::symlink_metadata(&caminho).is_ok().then_some(trava)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Um nome que não se adivinha: a semente do `RandomState` vem do sistema.
fn nome_novo() -> OsString {
    let semente = RandomState::new();
    let numero = |parte: u8| semente.hash_one((parte, std::process::id()));
    format!(
        "{PREFIXO}{:016x}{:016x}",
        numero(0),
        RandomState::new().hash_one(numero(1))
    )
    .into()
}

/// Se `nome` é o de uma pasta de foto deste programa.
pub fn e_nome_de_foto(nome: &OsStr) -> bool {
    nome.to_str()
        .and_then(|nome| nome.strip_prefix(PREFIXO))
        .is_some_and(|resto| {
            resto.len() == DIGITOS_DO_NOME
                && resto
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// Apaga a árvore inteira. Não segue ligação: a ligação sai, o que ela aponta fica.
fn apagar_arvore(pasta: &Path) -> io::Result<()> {
    match fs::remove_dir_all(pasta) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        outro => outro,
    }
}

/// Apaga as pastas de foto que uma queda deixou, na pasta de cache do usuário. Chamado ao abrir o programa,
/// fora da thread da janela, como a limpeza da leitura do Revit.
pub fn limpar_sobras() {
    if let Some(base) = pasta_base() {
        limpar_sobras_em(&base);
    }
}

/// Apaga as pastas de foto que uma queda deixou em `base`, sem tocar nas de outra instância viva.
/// Devolve quantas apagou. O que não der para apagar fica para a próxima vez.
pub fn limpar_sobras_em(base: &Path) -> usize {
    let Ok(entradas) = fs::read_dir(base) else {
        return 0;
    };
    entradas
        .flatten()
        .filter(|entrada| e_nome_de_foto(&entrada.file_name()))
        .filter(|entrada| limpar_sobra(&entrada.path()))
        .count()
}

/// Apaga uma pasta de foto, se ninguém a está usando.
fn limpar_sobra(pasta: &Path) -> bool {
    let tipo = |caminho: &Path| fs::symlink_metadata(caminho).map(|m| m.file_type());
    if !tipo(pasta).is_ok_and(|t| t.is_dir()) {
        return false;
    }
    let caminho = pasta.join(TRAVA);
    match tipo(&caminho) {
        // Queda entre criar a pasta e a trava: a pasta está vazia, e sai só se estiver.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return fs::remove_dir(pasta).is_ok(),
        Ok(t) if t.is_file() => {}
        _ => return false,
    }
    let Ok(trava) = OpenOptions::new().write(true).open(&caminho) else {
        return false;
    };
    let livre = trava.try_lock().is_ok();
    // Fecha a trava antes de apagar: no Windows, o arquivo aberto impede.
    drop(trava);
    livre && apagar_arvore(pasta).is_ok()
}

/// A pasta base das fotos: `AxiordosArq/foto-final` na pasta de cache do usuário. `None` se o sistema não diz onde
/// é a pasta do usuário: melhor não fazer foto do que usar uma pasta que outro usuário possa trocar.
pub fn pasta_base() -> Option<PathBuf> {
    pasta_base_a_partir_do_ambiente(|nome| std::env::var_os(nome))
}

pub fn pasta_base_a_partir_do_ambiente(
    ambiente: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    // Caminho relativo dependeria da pasta em que o programa foi aberto.
    let ler = |nome: &str| {
        ambiente(nome)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        ler("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        ler("HOME").map(|h| h.join("Library").join("Caches"))
    } else {
        ler("XDG_CACHE_HOME").or_else(|| ler("HOME").map(|h| h.join(".cache")))
    }?;
    Some(base.join("AxiordosArq").join("foto-final"))
}
