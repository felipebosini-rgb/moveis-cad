//! Operações de disco que o pacote repete em vários pontos: nova tentativa em `rename` e
//! remoção, sincronização com o disco e nomes de temporários.
//!
//! # Novas tentativas
//!
//! Antivírus, indexador de busca e clientes de sincronização (OneDrive) abrem arquivos por
//! instantes, sem compartilhar exclusão, e uma pasta de rede (SMB) falha de vez em quando
//! por um instante. Erro passageiro ([`erro_passageiro`]) repete a operação com espera
//! crescente (100 ms, dobrando até 1 s) até esgotar o orçamento de tempo
//! ([`Configuracao::tempo_de_novas_tentativas`](crate::Configuracao), padrão 3 s). As
//! esperas passam por [`Relogio::dormir`], que os testes trocam.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::ambiente::Relogio;

/// Primeira espera entre as tentativas; dobra a cada uma, até [`ESPERA_MAXIMA`].
const PRIMEIRA_ESPERA: Duration = Duration::from_millis(100);
const ESPERA_MAXIMA: Duration = Duration::from_secs(1);

/// Quem espera e por quanto tempo no total: o relógio (que dorme) e o orçamento de novas
/// tentativas da [`Configuracao`](crate::Configuracao).
#[derive(Clone, Copy)]
pub(crate) struct Espera<'a> {
    pub(crate) relogio: &'a dyn Relogio,
    pub(crate) orcamento: Duration,
}

impl<'a> Espera<'a> {
    pub(crate) fn nova(relogio: &'a dyn Relogio, orcamento: Duration) -> Self {
        Espera { relogio, orcamento }
    }

    /// As esperas entre as tentativas: 100 ms, 200, 400, 800, 1 s, 1 s... cortadas para a
    /// soma não passar do orçamento. Orçamento zero: nenhuma nova tentativa.
    pub(crate) fn esperas(&self) -> impl Iterator<Item = Duration> + use<> {
        let mut restante = self.orcamento;
        let mut proxima = PRIMEIRA_ESPERA;
        std::iter::from_fn(move || {
            if restante.is_zero() {
                return None;
            }
            let espera = proxima.min(restante);
            restante -= espera;
            proxima = (proxima * 2).min(ESPERA_MAXIMA);
            Some(espera)
        })
    }
}

/// Idade a partir da qual um temporário largado é considerado de uma queda (e não de uma
/// gravação em andamento em outra sessão).
pub(crate) const IDADE_DE_TEMPORARIO_ORFAO: Duration = Duration::from_secs(24 * 3600);

/// Se `nome` é nome de temporário que o pacote cria para o arquivo `base`: `.<base>.<hex>.tmp`
/// (gravação), `<base>.bak.<hex>.tmp` (cópia de segurança), `<base>.recuperacao.<hex>.tmp`
/// (arquivo de recuperação) ou, da trava, `<base>.trava.<hex>.tmp`, `<base>.trava.<hex>.antiga`
/// (a trava tomada, que sobra se a tomada falha) e `<base>.trava.<hex>.sonda` (a sonda da hora
/// do servidor), com `<hex>` de 32 hexadecimais.
pub(crate) fn e_temporario_de(base: &str, nome: &str) -> bool {
    let prefixo_e_sufixos: [(String, &[&str]); 4] = [
        (format!(".{base}."), &[".tmp"]),
        (format!("{base}.bak."), &[".tmp"]),
        (format!("{base}.recuperacao."), &[".tmp"]),
        (format!("{base}.trava."), &[".tmp", ".antiga", ".sonda"]),
    ];
    prefixo_e_sufixos.iter().any(|(prefixo, sufixos)| {
        nome.strip_prefix(prefixo.as_str()).is_some_and(|resto| {
            sufixos
                .iter()
                .any(|s| resto.strip_suffix(s).is_some_and(e_hex32))
        })
    })
}

fn e_hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Se `nome` é de temporário de recurso na pasta `<recuperação>.recursos/`:
/// `.<hash>.<extensao>.<hex>.tmp`.
pub(crate) fn e_temporario_de_recurso(nome: &str) -> bool {
    nome.strip_prefix('.')
        .and_then(|resto| resto.strip_suffix(".tmp"))
        .and_then(|resto| resto.rsplit_once('.'))
        .is_some_and(|(_, hex)| e_hex32(hex))
}

/// Se `nome` é de temporário de recuperação de projeto sem arquivo:
/// `<uuid>.recuperacao.<hex>.tmp`.
pub(crate) fn e_temporario_sem_arquivo(nome: &str) -> bool {
    nome.strip_suffix(".tmp")
        .and_then(|resto| resto.rsplit_once(".recuperacao."))
        .is_some_and(|(id, hex)| id.len() == 36 && e_hex32(hex))
}

/// Apaga em `pasta` os temporários de `base` (ver [`e_temporario_de`]) mais velhos que
/// [`IDADE_DE_TEMPORARIO_ORFAO`] em relação a `agora`: sobras de uma queda no meio de uma
/// gravação. Melhor esforço: o que não puder ser lido ou apagado fica (e não impede nada).
/// Devolve quantos apagou.
pub(crate) fn limpar_temporarios_orfaos(
    espera: Espera<'_>,
    pasta: &Path,
    base: &str,
    agora: SystemTime,
) -> usize {
    limpar_velhos(espera, pasta, |nome| e_temporario_de(base, nome), agora)
}

/// Como [`limpar_temporarios_orfaos`], para os arquivos de `pasta` que `reconhece` aceita
/// (só arquivos comuns com mais de [`IDADE_DE_TEMPORARIO_ORFAO`]).
pub(crate) fn limpar_velhos(
    espera: Espera<'_>,
    pasta: &Path,
    reconhece: impl Fn(&str) -> bool,
    agora: SystemTime,
) -> usize {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return 0;
    };
    let mut apagados = 0;
    for entrada in entradas.flatten() {
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        if !reconhece(nome) {
            continue;
        }
        let velho = fs::symlink_metadata(entrada.path())
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .and_then(|m| agora.duration_since(m).ok())
            .is_some_and(|idade| idade >= IDADE_DE_TEMPORARIO_ORFAO);
        if velho && remover(espera, &entrada.path()).is_ok() {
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
    // ERROR_DELETE_PENDING 303, ERROR_USER_MAPPED_FILE 1224; de rede (SMB): ERROR_UNEXP_NET_ERR
    // 59, ERROR_NETNAME_DELETED 64, ERROR_SEM_TIMEOUT 121.
    cfg!(windows)
        && matches!(
            e.raw_os_error(),
            Some(32 | 33 | 59 | 64 | 121 | 170 | 303 | 1224)
        )
}

/// Executa `operacao`; se falhar com erro passageiro, tenta de novo, com espera crescente
/// (ver o módulo) até esgotar o orçamento. Outros erros voltam na hora.
pub(crate) fn com_tentativas<T>(
    espera: Espera<'_>,
    mut operacao: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let mut esperas = espera.esperas();
    loop {
        match operacao() {
            Err(e) if erro_passageiro(&e) => match esperas.next() {
                Some(duracao) => espera.relogio.dormir(duracao),
                None => return Err(e),
            },
            outro => return outro,
        }
    }
}

/// `rename` com novas tentativas. Substitui o destino, se existir.
pub(crate) fn renomear(espera: Espera<'_>, de: &Path, para: &Path) -> io::Result<()> {
    com_tentativas(espera, || fs::rename(de, para))
}

/// Apaga o arquivo, com novas tentativas. Arquivo que não existe é sucesso.
pub(crate) fn remover(espera: Espera<'_>, caminho: &Path) -> io::Result<()> {
    match com_tentativas(espera, || fs::remove_file(caminho)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        outro => outro,
    }
}

/// Apaga o arquivo e ignora qualquer falha (limpeza de temporário).
pub(crate) fn remover_sem_erro(espera: Espera<'_>, caminho: &Path) {
    let _ = remover(espera, caminho);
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
        if let Ok(p) = fs::File::open(pasta) {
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
            format!("obra.axarq.trava.{hex}.tmp"),
            format!("obra.axarq.trava.{hex}.antiga"),
            format!("obra.axarq.trava.{hex}.sonda"),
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
            // A trava em si e o arquivo de vida de uma sessão não são temporários.
            "obra.axarq.trava".to_owned(),
            format!("obra.axarq.trava.viva.{hex}"),
            format!("obra.axarq.trava.{hex}.outra"),
            format!("obra.axarq.{hex}.antiga"),
        ] {
            assert!(!e_temporario_de("obra.axarq", &ruim), "{ruim}");
        }
        let hash = "a".repeat(64);
        assert!(e_temporario_de_recurso(&format!(".{hash}.png.{hex}.tmp")));
        assert!(!e_temporario_de_recurso(&format!("{hash}.png")));
        assert!(!e_temporario_de_recurso(".x.curto.tmp"));
        let id = "00000000-0000-0000-0000-0000000000ab";
        assert!(e_temporario_sem_arquivo(&format!(
            "{id}.recuperacao.{hex}.tmp"
        )));
        assert!(!e_temporario_sem_arquivo(&format!("{id}.recuperacao")));
        assert!(!e_temporario_sem_arquivo(&format!(
            "curto.recuperacao.{hex}.tmp"
        )));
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

    fn espera(relogio: &Registrador) -> Espera<'_> {
        Espera::nova(relogio, Duration::from_secs(3))
    }

    #[test]
    fn acesso_negado_passageiro_passa_na_terceira_tentativa() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r = com_tentativas(espera(&relogio), || {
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
    fn desiste_ao_esgotar_o_orcamento_de_tres_segundos() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r: io::Result<()> = com_tentativas(espera(&relogio), || {
            *chamadas.borrow_mut() += 1;
            Err(negado())
        });
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        let esperas = relogio.0.lock().unwrap();
        // 100, 200, 400, 800 ms, depois 1 s e o que sobra (500 ms).
        assert_eq!(
            *esperas,
            [100, 200, 400, 800, 1000, 500].map(Duration::from_millis)
        );
        assert_eq!(*chamadas.borrow(), esperas.len() + 1);
        assert_eq!(esperas.iter().sum::<Duration>(), Duration::from_secs(3));
    }

    #[test]
    fn o_orcamento_e_configuravel_e_zero_nao_repete() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r: io::Result<()> = com_tentativas(Espera::nova(&relogio, Duration::ZERO), || {
            *chamadas.borrow_mut() += 1;
            Err(negado())
        });
        assert!(r.is_err());
        assert_eq!(*chamadas.borrow(), 1);
        assert!(relogio.0.lock().unwrap().is_empty());

        let r: io::Result<()> =
            com_tentativas(Espera::nova(&relogio, Duration::from_millis(250)), || {
                Err(negado())
            });
        assert!(r.is_err());
        let esperas = relogio.0.lock().unwrap();
        assert_eq!(*esperas, [100, 150].map(Duration::from_millis));
    }

    #[cfg(windows)]
    #[test]
    fn codigos_de_rede_do_windows_sao_passageiros() {
        for codigo in [32, 33, 59, 64, 121, 170, 303, 1224] {
            assert!(
                erro_passageiro(&io::Error::from_raw_os_error(codigo)),
                "{codigo}"
            );
        }
        assert!(!erro_passageiro(&io::Error::from_raw_os_error(2)));
    }

    #[test]
    fn outros_erros_voltam_na_hora() {
        let relogio = Registrador::default();
        let chamadas = RefCell::new(0);
        let r: io::Result<()> = com_tentativas(espera(&relogio), || {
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
        renomear(espera(&relogio), &a, &b).unwrap();
        assert_eq!(fs::read_to_string(&b).unwrap(), "1");
        remover(espera(&relogio), &b).unwrap();
        remover(espera(&relogio), &b).unwrap(); // já não existe: sucesso
        assert!(
            renomear(espera(&relogio), &a, &b).is_err(),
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
