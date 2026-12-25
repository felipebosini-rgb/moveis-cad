//! O executável de verdade no papel de quem lê o `.rvt` (ver `src/leitura_rvt/`), chamado como o pai o chama:
//! prova que o desvio vem antes da janela, da configuração e da placa de vídeo. Os defeitos do filho e o papel
//! do pai são testados dentro do programa, em `src/leitura_rvt/testes.rs`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const ARGUMENTO: &str = "--axiordos-interno-ler-revit";
const PEDIDO_INVALIDO: i32 = 2;

/// Pasta temporária do teste, apagada no fim.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let pasta = std::env::temp_dir().join(format!(
            "axiordos-rvt-programa-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        Self(pasta)
    }

    fn sub(&self, nome: &str) -> PathBuf {
        let pasta = self.0.join(nome);
        fs::create_dir(&pasta).unwrap();
        pasta
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn amostra() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../leitor_rvt/tests/dados")
        .join("structural-2023.rvt")
}

/// O pedido como o pai o grava (o formato está em `src/leitura_rvt/mensagem.rs`).
fn pedido(caminho: &Path) -> Vec<u8> {
    let texto = caminho.to_str().unwrap();
    let caminho: Vec<u8> = if cfg!(windows) {
        texto.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        texto.as_bytes().to_vec()
    };
    let mut bytes = b"AXRVTP01".to_vec();
    bytes.extend_from_slice(&60_000u64.to_le_bytes());
    bytes.extend_from_slice(&(caminho.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&caminho);
    bytes
}

/// Chama o programa sem tela e com a pasta do usuário em `usuario`, para ver se ele a toca.
fn chamar(usuario: &Path, argumentos: &[&Path]) -> Child {
    let mut comando = Command::new(env!("CARGO_BIN_EXE_axiordos-arq"));
    comando.arg(ARGUMENTO).args(argumentos);
    for variavel in ["DISPLAY", "WAYLAND_DISPLAY"] {
        comando.env_remove(variavel);
    }
    for variavel in [
        "HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
    ] {
        comando.env(variavel, usuario);
    }
    comando
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// Se a janela abrisse, o programa não acabaria nunca.
fn esperar(mut processo: Child) -> ExitStatus {
    let inicio = Instant::now();
    loop {
        if let Some(saida) = processo.try_wait().unwrap() {
            return saida;
        }
        if inicio.elapsed() > Duration::from_secs(60) {
            let _ = processo.kill();
            let _ = processo.wait();
            panic!("o programa não acabou");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn vazia(pasta: &Path) -> bool {
    fs::read_dir(pasta).unwrap().next().is_none()
}

/// As linhas do IFC, sem as duas que levam a hora em que ele foi escrito.
fn sem_a_hora(ifc: &[u8]) -> Vec<&str> {
    let texto = std::str::from_utf8(ifc).expect("o IFC é texto");
    let linhas: Vec<&str> = texto
        .lines()
        .filter(|l| !l.starts_with("FILE_NAME(") && !l.contains("=IFCOWNERHISTORY("))
        .collect();
    assert_eq!(linhas.len() + 2, texto.lines().count());
    linhas
}

#[test]
fn o_programa_le_o_projeto_e_sai_sem_abrir_mais_nada() {
    let teste = Pasta::nova();
    let usuario = teste.sub("usuario");
    let leitura = teste.sub("leitura-0123456789abcdef0123456789abcdef");
    fs::write(leitura.join("pedido"), pedido(&amostra())).unwrap();

    let mut processo = chamar(&usuario, &[&leitura]);
    let mut entrada = processo.stdin.take().unwrap();
    entrada.write_all(b"C").unwrap();
    let saida = esperar(processo);
    drop(entrada);

    assert_eq!(saida.code(), Some(0));
    let resposta = fs::read(leitura.join("resposta")).unwrap();
    let direta =
        leitor_rvt::ler_arquivo(amostra(), &leitor_rvt::Opcoes::default()).expect("a amostra");
    assert!(resposta.starts_with(b"AXRVTR01\x01"));
    let (_, ifc) = resposta.split_at(resposta.len() - direta.ifc.len());
    assert_eq!(sem_a_hora(ifc), sem_a_hora(&direta.ifc));
    assert!(vazia(&usuario), "o filho mexeu na pasta do usuário");
}

#[test]
fn o_argumento_passado_a_mao_nao_faz_nada() {
    let teste = Pasta::nova();
    let usuario = teste.sub("usuario");
    let pessoal = teste.sub("documentos");
    // O nome certo, mas sem um pedido de verdade.
    let falsa = teste.sub("leitura-0123456789abcdef0123456789abcdef");
    fs::write(falsa.join("pedido"), "qualquer coisa").unwrap();
    for argumentos in [
        &[][..],
        &[pessoal.as_path()],
        &[falsa.as_path()],
        &[falsa.as_path(), pessoal.as_path()],
    ] {
        let mut processo = chamar(&usuario, argumentos);
        let entrada = processo.stdin.take();
        assert_eq!(esperar(processo).code(), Some(PEDIDO_INVALIDO));
        drop(entrada);
    }
    assert!(vazia(&usuario) && vazia(&pessoal));
    assert_eq!(fs::read_dir(&falsa).unwrap().count(), 1);
}
