//! Operações de disco que o pacote repete em vários pontos: nova tentativa em `rename` e
//! remoção, sincronização com o disco e nomes de temporários.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::ambiente::Relogio;

/// Esperas entre as tentativas (5 tentativas, 1 s de espera no total).
const ESPERAS: [Duration; 4] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(300),
    Duration::from_millis(400),
];

/// Idade a partir da qual um temporário largado é considerado de uma queda (e não de uma
/// gravação em andamento em outra sessão).
pub(crate) const IDADE_DE_TEMPORARIO_ORFAO: Duration = Duration::from_secs(24 * 3600);

/// Se `nome` é nome de temporário que o pacote cria para o arquivo `base`: `.<base>.<hex>.tmp`
/// (gravação), `<base>.bak.<hex>.tmp` (cópia de segurança) ou `<base>.recuperacao.<hex>.tmp`
/// (arquivo de recuperação), com `<hex>` de 32 hexadecimais.
pub(crate) fn e_temporario_de(base: &str, nome: &str) -> bool {
    let hex = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
    [
        format!(".{base}."),
        format!("{base}.bak."),
        format!("{base}.recuperacao."),
    ]
    .iter()
    .any(|prefixo| {
        nome.strip_prefix(prefixo.as_str())
            .and_then(|resto| resto.strip_suffix(".tmp"))
            .is_some_and(hex)
    })
}

/// Apaga em `pasta` os temporários de `base` (ver [`e_temporario_de`]) mais velhos que
/// [`IDADE_DE_TEMPORARIO_ORFAO`] em relação a `agora`: sobras de uma queda no meio de uma
/// gravação. Melhor esforço: o que não puder ser lido ou apagado fica (e não impede nada).
/// Devolve quantos apagou.
pub(crate) fn limpar_temporarios_orfaos(
    relogio: &dyn Relogio,
    pasta: &Path,
    base: &str,
    agora: SystemTime,
) -> usize {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return 0;
    };
    let mut apagados = 0;
    for entrada in entradas.flatten() {
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        if !e_temporario_de(base, nome) {
            continue;
        }
        let velho = fs::symlink_metadata(entrada.path())
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .and_then(|m| agora.duration_since(m).ok())
            .is_some_and(|idade| idade >= IDADE_DE_TEMPORARIO_ORFAO);
        if velho && remover(relogio, &entrada.path()).is_ok() {
            apagados += 1;
        }
    }
    apagados
}

/// Se o erro costuma ser passageiro. No Windows, antivírus, indexador de busca e clientes de
/// sincronização (OneDrive) abrem arquivos por instantes, sem compartilhar exclusão: o
/// `rename` e a remoção falham com acesso negado ou violação de compartilhamento e passam
/// logo depois. No Unix só o acesso negado conta (e repetir é inofensivo).
pub(crate) fn erro_passageiro(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::PermissionDenied {
        return true;
    }
    // ERROR_SHARING_VIOLATION 32, ERROR_LOCK_VIOLATION 33, ERROR_BUSY 170,
    // ERROR_DELETE_PENDING 303, ERROR_USER_MAPPED_FILE 1224.
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33 | 170 | 303 | 1224))
}

/// Executa `operacao`; se falhar com erro passageiro, tenta de novo, com espera crescente
/// (100, 200, 300 e 400 ms: até 5 tentativas e 1 s). Outros erros voltam na hora.
pub(crate) fn com_tentativas<T>(
    relogio: &dyn Relogio,
    mut operacao: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let mut esperas = ESPERAS.iter();
    loop {
        match operacao() {
            Err(e) if erro_passageiro(&e) => match esperas.next() {
                Some(espera) => relogio.dormir(*espera),
                None => return Err(e),
            },
            outro => return outro,
        }
    }
}

/// `rename` com novas tentativas. Substitui o destino, se existir.
pub(crate) fn renomear(relogio: &dyn Relogio, de: &Path, para: &Path) -> io::Result<()> {
    com_tentativas(relogio, || fs::rename(de, para))
}

/// Apaga o arquivo, com novas tentativas. Arquivo que não existe é sucesso.
pub(crate) fn remover(relogio: &dyn Relogio, caminho: &Path) -> io::Result<()> {
    match com_tentativas(relogio, || fs::remove_file(caminho)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        outro => outro,
    }
}

/// Apaga o arquivo e ignora qualquer falha (limpeza de temporário).
pub(crate) fn remover_sem_erro(relogio: &dyn Relogio, caminho: &Path) {
    let _ = remover(relogio, caminho);
}

/// Sincroniza com o disco um arquivo já fechado, abrindo-o **com acesso de escrita**: no
/// Windows `FlushFileBuffers` exige o direito de escrita, e abrir só para leitura (como em
/// `File::open`) faz `sync_all` falhar com acesso negado.
pub(crate) fn sincronizar_arquivo(caminho: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(caminho)?.sync_all()
}

/// Sincroniza a pasta do arquivo, para o `rename` sobreviver a queda de energia. Só no
/// Unix: no Windows a biblioteca padrão não abre pasta como arquivo, e o NTFS registra a
/// troca no próprio diário. Melhor esforço: o `rename` já aconteceu, e uma falha aqui não
/// desfaz a gravação.
pub(crate) fn sincronizar_pasta(arquivo: &Path) {
    #[cfg(unix)]
    if let Some(pasta) = arquivo.parent() {
        let pasta = if pasta.as_os_str().is_empty() {
            Path::new(".")
        } else {
            pasta
        };
        if let Ok(p) = File::open(pasta) {
            let _ = p.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = arquivo;
}

/// O caminho absoluto "canônico" de um arquivo que pode ainda não existir: pasta canônica
/// (links resolvidos) mais o nome. No Windows, em minúsculas (o sistema não diferencia).
pub(crate) fn caminho_canonico(arquivo: &Path) -> std::path::PathBuf {
    let pasta = arquivo
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let pasta = fs::canonicalize(pasta)
        .or_else(|_| std::path::absolute(pasta))
        .unwrap_or_else(|_| pasta.to_owned());
    let nome = arquivo.file_name().unwrap_or_default();
    let canonico = pasta.join(nome);
    if cfg!(windows) {
        std::path::PathBuf::from(canonico.to_string_lossy().to_lowercase())
    } else {
        canonico
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn reconhece_so_os_temporarios_do_proprio_arquivo() {
        let hex = "0123456789abcdef0123456789abcdef";
        for bom in [
            format!(".obra.axarq.{hex}.tmp"),
            format!("obra.axarq.bak.{hex}.tmp"),
            format!("obra.axarq.recuperacao.{hex}.tmp"),
        ] {
            assert!(e_temporario_de("obra.axarq", &bom), "{bom}");
        }
        for ruim in [
            format!(".outra.axarq.{hex}.tmp"),
            ".obra.axarq.curto.tmp".to_owned(),
            format!(".obra.axarq.{hex}"),
            format!(".obra.axarq.{}.tmp", "g".repeat(32)),
            "obra.axarq.tmp".to_owned(),
            "obra.axarq".to_owned(),
        ] {
            assert!(!e_temporario_de("obra.axarq", &ruim), "{ruim}");
        }
    }

    use std::cell::RefCell;
    use std::sync::Mutex;
    use std::time::SystemTime;

    use super::*;

    /// Relógio que só registra as esperas (não dorme).
    #[derive(Debug, Default)]
    struct Registrador(Mutex<Vec<Duration>>);

    impl Relogio for Registrador {
        fn agora(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH
        }
        fn dormir(&self, d: Duration) {
            self.0.lock().unwrap().push(d);
        }
    }

    fn negado() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }

    #[test]
    fn acesso_negado_passageiro_passa_na_terceira_tentativa() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r = com_tentativas(&relogio, || {
            *chamadas.borrow_mut() += 1;
            if *chamadas.borrow() < 3 {
                Err(negado())
            } else {
                Ok(7)
            }
        });
        assert_eq!(r.unwrap(), 7);
        assert_eq!(*chamadas.borrow(), 3);
        assert_eq!(
            *relogio.0.lock().unwrap(),
            [Duration::from_millis(100), Duration::from_millis(200)],
            "espera crescente entre as tentativas"
        );
    }

    #[test]
    fn desiste_depois_de_cinco_tentativas_e_um_segundo() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r: io::Result<()> = com_tentativas(&relogio, || {
            *chamadas.borrow_mut() += 1;
            Err(negado())
        });
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(*chamadas.borrow(), 5);
        let esperas = relogio.0.lock().unwrap();
        assert_eq!(esperas.len(), 4);
        assert!(esperas.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(esperas.iter().sum::<Duration>(), Duration::from_secs(1));
    }

    #[test]
    fn outros_erros_voltam_na_hora() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r: io::Result<()> = com_tentativas(&relogio, || {
            *chamadas.borrow_mut() += 1;
            Err(io::Error::from(io::ErrorKind::NotFound))
        });
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(*chamadas.borrow(), 1);
        assert!(relogio.0.lock().unwrap().is_empty());
    }

    #[test]
    fn renomear_e_remover_usam_as_tentativas() {
        let dir = std::env::temp_dir().join(format!("arquivo-disco-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let relogio = Registrador::default();
        let a = dir.join("a");
        let b = dir.join("b");
        fs::write(&a, "1").unwrap();
        fs::write(&b, "2").unwrap();
        renomear(&relogio, &a, &b).unwrap();
        assert_eq!(fs::read_to_string(&b).unwrap(), "1");
        remover(&relogio, &b).unwrap();
        remover(&relogio, &b).unwrap(); // já não existe: sucesso
        assert!(
            renomear(&relogio, &a, &b).is_err(),
            "origem inexistente é erro (e não repete)"
        );
        assert!(relogio.0.lock().unwrap().is_empty());
        sincronizar_arquivo(&dir.join("nada")).unwrap_err();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sincronizar_arquivo_abre_com_escrita() {
        let dir = std::env::temp_dir().join(format!("arquivo-disco-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x");
        fs::write(&f, "x").unwrap();
        sincronizar_arquivo(&f).unwrap();
        let _ = fs::remove_dir_all(dir);
    }
}
