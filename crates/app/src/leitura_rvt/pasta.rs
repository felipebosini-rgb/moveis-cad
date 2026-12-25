//! A pasta temporária de cada leitura: nome único, só do usuário, apagada em todo caminho. Fica dentro da
//! pasta de cache do usuário (`%LOCALAPPDATA%` no Windows, que os outros usuários não leem nem alteram), e não
//! na pasta temporária do sistema, que pode ser de todos.
//!
//! Quem lê segura um bloqueio do sistema no arquivo `trava` da pasta. O sistema o solta quando o processo
//! acaba, de qualquer jeito: pasta sem bloqueio é sobra de queda, e pasta bloqueada é de um programa vivo.
//!
//! Só se apagam os arquivos de nome conhecido, um a um, e depois a pasta vazia. Nunca se desce em subpasta nem
//! se segue ligação.

use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::hash::BuildHasher;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// O caminho do `.rvt` e o prazo, que o pai grava.
pub const PEDIDO: &str = "pedido";
/// O IFC e o relatório, que o filho grava.
pub const RESPOSTA: &str = "resposta";
/// A saída de erro do filho: pode ter nome de arquivo do cliente, e some com a pasta.
pub const ERROS: &str = "erros";
/// O arquivo do bloqueio de quem está lendo.
const TRAVA: &str = "trava";
/// Tudo o que uma leitura põe na pasta, fora a trava, que sai por último.
const CONTEUDO: [&str; 3] = [PEDIDO, RESPOSTA, ERROS];

const PREFIXO: &str = "leitura-";
const DIGITOS_DO_NOME: usize = 32;
/// Quantos nomes se tentam. Um nome só falha se já existe ou se outra instância o limpou ao nascer.
const TENTATIVAS_DE_CRIAR: usize = 20;
/// No Windows, um antivírus pode segurar por instantes um arquivo recém-fechado.
const TENTATIVAS_DE_APAGAR: usize = 10;
const ESPERA_PARA_APAGAR: Duration = Duration::from_millis(50);

/// A pasta de uma leitura. No `Drop`, ela é apagada.
#[derive(Debug)]
pub struct PastaDaLeitura {
    caminho: PathBuf,
    /// O bloqueio de quem está lendo. `None` só no fim do `Drop`.
    trava: Option<File>,
}

impl PastaDaLeitura {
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
            "nenhum nome livre para a pasta da leitura",
        ))
    }

    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    pub fn arquivo(&self, nome: &str) -> PathBuf {
        self.caminho.join(nome)
    }
}

impl Drop for PastaDaLeitura {
    fn drop(&mut self) {
        for _ in 0..TENTATIVAS_DE_APAGAR {
            if apagar(&self.caminho, &mut self.trava).is_ok() {
                return;
            }
            std::thread::sleep(ESPERA_PARA_APAGAR);
        }
        // Não deu: o bloqueio sai com a estrutura, e a próxima abertura do programa a limpa.
    }
}

/// Permissão só do dono, no Unix. No Windows a pasta herda a da pasta do usuário.
fn so_do_usuario(construtor: &mut DirBuilder) -> &mut DirBuilder {
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(construtor, 0o700);
    construtor
}

/// Cria e bloqueia o arquivo da trava de uma pasta recém-criada. `None` se a limpeza de outra instância
/// chegou à pasta antes do bloqueio: ela é apagada por lá, e quem cria tenta outro nome.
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

/// Se `nome` é o de uma pasta de leitura deste programa.
pub fn e_nome_de_leitura(nome: &OsStr) -> bool {
    nome.to_str()
        .and_then(|nome| nome.strip_prefix(PREFIXO))
        .is_some_and(|resto| {
            resto.len() == DIGITOS_DO_NOME
                && resto
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// Apaga os arquivos conhecidos, a trava e a pasta vazia, nessa ordem. Se algum não sai, a trava fica: a
/// pasta continua reconhecível para a próxima limpeza.
fn apagar(pasta: &Path, trava: &mut Option<File>) -> io::Result<()> {
    for nome in CONTEUDO.iter().chain(&[TRAVA]) {
        tolerar_ausente(fs::remove_file(pasta.join(nome)))?;
    }
    // No Windows, a pasta só fica vazia de verdade depois de fechado o arquivo que estava aberto.
    *trava = None;
    tolerar_ausente(fs::remove_dir(pasta))
}

fn tolerar_ausente(resultado: io::Result<()>) -> io::Result<()> {
    match resultado {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        outro => outro,
    }
}

/// Apaga as pastas que uma queda deixou, sem tocar nas de outra instância viva. O que não der para apagar
/// fica para a próxima vez.
pub fn limpar_sobras() {
    if let Some(base) = pasta_base() {
        limpar_sobras_em(&base);
    }
}

/// Como [`limpar_sobras`], na pasta `base`. Devolve quantas pastas apagou.
pub fn limpar_sobras_em(base: &Path) -> usize {
    let Ok(entradas) = fs::read_dir(base) else {
        return 0;
    };
    entradas
        .flatten()
        .filter(|entrada| e_nome_de_leitura(&entrada.file_name()))
        .filter(|entrada| limpar_sobra(&entrada.path()))
        .count()
}

/// Apaga uma pasta de leitura, se ninguém a está usando.
fn limpar_sobra(pasta: &Path) -> bool {
    let tipo = |caminho: &Path| fs::symlink_metadata(caminho).map(|m| m.file_type());
    if !tipo(pasta).is_ok_and(|t| t.is_dir()) {
        return false;
    }
    let caminho = pasta.join(TRAVA);
    match tipo(&caminho) {
        // Queda entre criar a pasta e a trava: só sai se estiver vazia. Se for outra instância criando a
        // dela agora, ela percebe que a pasta sumiu e tenta outro nome.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return fs::remove_dir(pasta).is_ok(),
        Ok(t) if t.is_file() => {}
        _ => return false,
    }
    let Ok(trava) = OpenOptions::new().write(true).open(&caminho) else {
        return false;
    };
    trava.try_lock().is_ok() && apagar(pasta, &mut Some(trava)).is_ok()
}

/// Onde ficam as pastas de leitura deste usuário. `None` se o sistema não diz onde é a pasta dele: melhor não
/// ler do que usar uma pasta que outro usuário possa trocar.
pub fn pasta_base() -> Option<PathBuf> {
    pasta_base_a_partir_do_ambiente(|nome| std::env::var_os(nome))
}

fn pasta_base_a_partir_do_ambiente(ambiente: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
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
    Some(base.join("AxiordosArq").join("leitura-revit"))
}

#[cfg(test)]
mod testes {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::super::testes::PastaDeTeste;
    use super::*;

    /// Uma pasta como a que uma queda deixa: com a trava solta e os arquivos da leitura.
    fn sobra(base: &Path) -> PathBuf {
        let pasta = base.join(nome_novo());
        fs::create_dir(&pasta).unwrap();
        for nome in CONTEUDO.iter().chain(&[TRAVA]) {
            fs::write(pasta.join(nome), b"x").unwrap();
        }
        pasta
    }

    #[test]
    fn a_pasta_nasce_unica_e_some_no_fim() {
        let base = PastaDeTeste::nova();
        let a = PastaDaLeitura::criar(&base.0).unwrap();
        let b = PastaDaLeitura::criar(&base.0).unwrap();
        assert_ne!(a.caminho(), b.caminho());
        assert!(e_nome_de_leitura(a.caminho().file_name().unwrap()));
        for nome in CONTEUDO {
            fs::write(a.arquivo(nome), b"x").unwrap();
        }
        drop(a);
        drop(b);
        assert!(base.vazia());
    }

    #[cfg(unix)]
    #[test]
    fn so_o_dono_le_a_pasta() {
        use std::os::unix::fs::PermissionsExt;
        let teste = PastaDeTeste::nova();
        let base = teste.0.join("base-nova");
        let pasta = PastaDaLeitura::criar(&base).unwrap();
        for p in [base.as_path(), pasta.caminho()] {
            let modo = fs::metadata(p).unwrap().permissions().mode();
            assert_eq!(modo & 0o777, 0o700);
        }
    }

    #[test]
    fn a_limpeza_apaga_a_sobra_e_preserva_a_viva() {
        let base = PastaDeTeste::nova();
        let viva = PastaDaLeitura::criar(&base.0).unwrap();
        fs::write(viva.arquivo(PEDIDO), b"x").unwrap();
        let antiga = sobra(&base.0);
        let vazia = base.0.join(nome_novo());
        fs::create_dir(&vazia).unwrap();
        assert_eq!(limpar_sobras_em(&base.0), 2);
        assert!(!antiga.exists() && !vazia.exists());
        assert!(viva.arquivo(PEDIDO).exists() && viva.arquivo(TRAVA).exists());
    }

    #[test]
    fn a_limpeza_nao_toca_no_que_nao_e_dela() {
        let base = PastaDeTeste::nova();
        let outra = base.0.join("leitura-do-cliente");
        fs::create_dir(&outra).unwrap();
        fs::write(outra.join(TRAVA), b"x").unwrap();
        // Uma sobra em que alguém pôs outra coisa: a pasta e o que não é nosso ficam.
        let mexida = sobra(&base.0);
        fs::create_dir(mexida.join("sub")).unwrap();
        fs::write(mexida.join("sub").join("importante"), b"x").unwrap();
        assert_eq!(limpar_sobras_em(&base.0), 0);
        assert!(outra.join(TRAVA).exists());
        assert!(mexida.join("sub").join("importante").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_limpeza_nao_segue_ligacao() {
        use std::os::unix::fs::symlink;
        let base = PastaDeTeste::nova();
        let fora = PastaDeTeste::nova();
        let alvo = sobra(&fora.0);
        // A pasta inteira é uma ligação.
        symlink(&alvo, base.0.join(nome_novo())).unwrap();
        // A pasta é nossa, e a resposta dentro dela é uma ligação.
        let com_ligacao = sobra(&base.0);
        fs::remove_file(com_ligacao.join(RESPOSTA)).unwrap();
        symlink(alvo.join(RESPOSTA), com_ligacao.join(RESPOSTA)).unwrap();
        assert_eq!(limpar_sobras_em(&base.0), 1);
        assert!(!com_ligacao.exists());
        for nome in CONTEUDO.iter().chain(&[TRAVA]) {
            assert!(alvo.join(nome).exists(), "{nome}");
        }
    }

    /// A junção (`mklink /J`) é a ligação de pasta que qualquer usuário cria no Windows, sem permissão especial.
    #[cfg(windows)]
    #[test]
    fn a_limpeza_nao_segue_juncao() {
        fn juncao(ligacao: &Path, alvo: &Path) {
            let saida = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([ligacao, alvo])
                .output()
                .unwrap();
            assert!(saida.status.success(), "mklink: {saida:?}");
            // A junção está mesmo lá e leva ao alvo.
            assert!(ligacao.join(TRAVA).exists());
        }
        let base = PastaDeTeste::nova();
        let fora = PastaDeTeste::nova();
        let alvo = sobra(&fora.0);
        // A pasta inteira é uma junção.
        let inteira = base.0.join(nome_novo());
        juncao(&inteira, &alvo);
        // A pasta é nossa, e a resposta, ou a trava, dentro dela é uma junção.
        for nome in [RESPOSTA, TRAVA] {
            let com_juncao = sobra(&base.0);
            fs::remove_file(com_juncao.join(nome)).unwrap();
            juncao(&com_juncao.join(nome), &alvo);
        }
        limpar_sobras_em(&base.0);
        assert!(inteira.exists());
        for nome in CONTEUDO.iter().chain(&[TRAVA]) {
            assert!(alvo.join(nome).exists(), "{nome}");
        }
    }

    /// Avisa as threads de limpeza para pararem, também quando o teste falha no meio.
    struct Parar<'a>(&'a AtomicBool);

    impl Drop for Parar<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn criar_e_limpar_ao_mesmo_tempo_nunca_perde_uma_pasta_viva() {
        let base = PastaDeTeste::nova();
        let parar = AtomicBool::new(false);
        std::thread::scope(|escopo| {
            let _parar = Parar(&parar);
            for _ in 0..3 {
                escopo.spawn(|| {
                    while !parar.load(Ordering::Relaxed) {
                        limpar_sobras_em(&base.0);
                    }
                });
            }
            for _ in 0..1000 {
                let pasta = PastaDaLeitura::criar(&base.0).expect("criar com a limpeza correndo");
                fs::write(pasta.arquivo(PEDIDO), b"x").expect("a pasta viva continua lá");
                assert!(pasta.arquivo(TRAVA).exists());
            }
        });
        limpar_sobras_em(&base.0);
        assert!(base.vazia());
    }

    #[test]
    fn nome_de_leitura_e_exato() {
        assert!(e_nome_de_leitura(&nome_novo()));
        for nome in [
            "leitura-",
            "leitura-0123",
            "leitura-0123456789ABCDEF0123456789ABCDEF",
            "leitura-0123456789abcdef0123456789abcdef0",
            "x-leitura-0123456789abcdef0123456789abcdef",
        ] {
            assert!(!e_nome_de_leitura(OsStr::new(nome)), "{nome}");
        }
    }

    #[test]
    fn sem_pasta_do_usuario_nao_ha_base() {
        assert_eq!(pasta_base_a_partir_do_ambiente(|_| None), None);
        assert_eq!(
            pasta_base_a_partir_do_ambiente(|_| Some("relativa".into())),
            None
        );
        let raiz = std::env::temp_dir();
        let base = pasta_base_a_partir_do_ambiente(|_| Some(raiz.clone().into())).unwrap();
        assert!(base.starts_with(&raiz) && base.ends_with("AxiordosArq/leitura-revit"));
    }
}
