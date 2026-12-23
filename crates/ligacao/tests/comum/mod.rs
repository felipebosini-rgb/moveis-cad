//! Servidor de mentira para as provas de rede: `127.0.0.1` numa porta livre, uma thread por
//! conexão, só biblioteca padrão e `sha2`. Usado pelos testes `tests/rede_windows.rs` e pelo
//! exemplo `examples/prova_rede.rs`, que incluem este mesmo arquivo.
//!
//! Caminhos:
//! - `GET /ok`: 200 com [`TAMANHO_DO_OK`] bytes conhecidos ([`corpo_do_ok`]).
//! - `GET /redireciona`: 302 para `/ok` (a contagem de [`ServidorDeMentira::pedidos_em_ok`] não sobe).
//! - `POST /recebe`: lê exatamente o `Content-Length` e responde 200 com o sha256 em hexadecimal.
//! - `GET /lento`: anuncia 100 MB e manda 1 KB a cada 100 ms, até a conexão cair.
//! - `GET /mudo`: aceita e nunca responde (até a conexão cair ou por 20 s).
//! - `GET /cortado`: anuncia 1000 bytes, manda 500 e fecha.
//! - `GET /sem-tamanho`: 200 sem `Content-Length`, 5000 bytes, fecha.
//! - `GET /em-blocos`: 200 com `Transfer-Encoding: chunked` e sem `Content-Length`; o corpo é
//!   [`corpo_em_blocos`], em blocos de 1 byte, 1 000 bytes, 100 000 bytes, pausa de 300 ms e o resto.
//! - `GET /em-blocos-cortado`: a mesma cabeça, um bloco inteiro de 1 000 bytes, e fecha sem o
//!   bloco final.
//! - `GET /grande`: 200 com `Content-Length` de [`TAMANHO_DO_GRANDE`] (50 MB), mandado em pedaços
//!   de 64 KB com o conteúdo de [`Padrao`].
//! - `GET /cabecalhos`: 200 com a cabeça do pedido recebido como corpo.
//! - `POST /recusa`: 413 sem ler o corpo, e fecha.
//! - `POST /nao-le`: lê só a cabeça e segura a conexão sem ler o corpo, até parar ou 20 s. O
//!   cliente que manda um corpo grande fica preso na escrita, o que testa o cancelamento.
//! - `GET /pede-senha`: 401 com `WWW-Authenticate: Negotiate` e `NTLM`. Conta os pedidos
//!   ([`ServidorDeMentira::pedidos_em_pede_senha`]) e guarda se algum trouxe `Authorization`
//!   ([`ServidorDeMentira::mandou_autorizacao`]).

#![allow(dead_code)]

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// Tamanho do corpo de `GET /ok`.
pub const TAMANHO_DO_OK: usize = 100_000;
/// Tamanho do corpo de `GET /grande`: 50 MB.
pub const TAMANHO_DO_GRANDE: u64 = 50 * 1024 * 1024;
/// Limite da cabeça do pedido lida pelo servidor.
const LIMITE_DA_CABECA: usize = 16 * 1024;
/// Cabeça de `GET /em-blocos` e `GET /em-blocos-cortado`: resposta em blocos, sem tamanho.
const CABECA_EM_BLOCOS: &str =
    "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";

/// Byte número `i` do padrão de teste (período 251, para pegar deslocamento).
pub fn padrao(i: u64) -> u8 {
    (i.wrapping_mul(7).wrapping_add(3) % 251) as u8
}

/// Corpo conhecido de `GET /ok`.
pub fn corpo_do_ok() -> Vec<u8> {
    (0..TAMANHO_DO_OK as u64).map(padrao).collect()
}

/// Corpo de `GET /em-blocos`: o de `GET /ok` seguido dele mesmo (200 000 bytes).
pub fn corpo_em_blocos() -> Vec<u8> {
    let um = corpo_do_ok();
    let mut corpo = um.clone();
    corpo.extend(um);
    corpo
}

/// Leitor que produz `tamanho` bytes do padrão, sem alocar tudo de uma vez.
pub struct Padrao {
    pub tamanho: u64,
    pub posicao: u64,
}

impl Padrao {
    pub fn novo(tamanho: u64) -> Padrao {
        Padrao {
            tamanho,
            posicao: 0,
        }
    }
}

impl Read for Padrao {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let restante = self.tamanho - self.posicao;
        let n = restante.min(buf.len() as u64) as usize;
        for (k, b) in buf[..n].iter_mut().enumerate() {
            *b = padrao(self.posicao + k as u64);
        }
        self.posicao += n as u64;
        Ok(n)
    }
}

/// sha256 em hexadecimal minúsculo.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Destino que não guarda o corpo: só soma o sha256 e conta os bytes.
pub struct Digerido {
    pub sha: Sha256,
    pub bytes: u64,
}

impl Digerido {
    pub fn novo() -> Digerido {
        Digerido {
            sha: Sha256::new(),
            bytes: 0,
        }
    }

    /// sha256 do que já passou, em hexadecimal minúsculo. Não encerra o cálculo.
    pub fn sha_em_hex(&self) -> String {
        hex(self.sha.clone().finalize().as_slice())
    }
}

impl Write for Digerido {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.sha.update(buf);
        self.bytes += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// sha256 de tudo que `leitor` produzir.
pub fn sha_do_leitor(mut leitor: impl Read) -> String {
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match leitor.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hash.update(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => panic!("leitor de teste falhou: {e}"),
        }
    }
    hex(hash.finalize().as_slice())
}

/// Servidor em `127.0.0.1` numa porta livre. Para ao sair do escopo.
pub struct ServidorDeMentira {
    porta: u16,
    parar: Arc<AtomicBool>,
    pedidos_em_ok: Arc<AtomicUsize>,
    pedidos_em_pede_senha: Arc<AtomicUsize>,
    autorizacao: Arc<AtomicBool>,
}

impl ServidorDeMentira {
    pub fn iniciar() -> ServidorDeMentira {
        let ouvinte = TcpListener::bind("127.0.0.1:0").expect("porta livre");
        let porta = ouvinte.local_addr().expect("endereço local").port();
        ouvinte
            .set_nonblocking(true)
            .expect("ouvinte não bloqueante");
        let parar = Arc::new(AtomicBool::new(false));
        let pedidos_em_ok = Arc::new(AtomicUsize::new(0));
        let pedidos_em_pede_senha = Arc::new(AtomicUsize::new(0));
        let autorizacao = Arc::new(AtomicBool::new(false));
        let p = Arc::clone(&parar);
        let c = Arc::clone(&pedidos_em_ok);
        let s = Arc::clone(&pedidos_em_pede_senha);
        let a = Arc::clone(&autorizacao);
        thread::spawn(move || {
            while !p.load(Ordering::SeqCst) {
                match ouvinte.accept() {
                    Ok((conexao, _)) => {
                        let (p2, c2, s2, a2) = (
                            Arc::clone(&p),
                            Arc::clone(&c),
                            Arc::clone(&s),
                            Arc::clone(&a),
                        );
                        thread::spawn(move || atender(conexao, &p2, &c2, &s2, &a2));
                    }
                    // Erro no `accept` (inclusive o "nada para aceitar" do modo sem bloqueio):
                    // dorme e segue. Só `parar` encerra o laço.
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        ServidorDeMentira {
            porta,
            parar,
            pedidos_em_ok,
            pedidos_em_pede_senha,
            autorizacao,
        }
    }

    pub fn porta(&self) -> u16 {
        self.porta
    }

    /// Quantos `GET /ok` chegaram.
    pub fn pedidos_em_ok(&self) -> usize {
        self.pedidos_em_ok.load(Ordering::SeqCst)
    }

    /// Quantos `GET /pede-senha` chegaram.
    pub fn pedidos_em_pede_senha(&self) -> usize {
        self.pedidos_em_pede_senha.load(Ordering::SeqCst)
    }

    /// `true` se algum `GET /pede-senha` trouxe cabeçalho `Authorization`.
    pub fn mandou_autorizacao(&self) -> bool {
        self.autorizacao.load(Ordering::SeqCst)
    }
}

impl Drop for ServidorDeMentira {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
    }
}

fn atender(
    mut conexao: TcpStream,
    parar: &AtomicBool,
    pedidos_em_ok: &AtomicUsize,
    pedidos_em_pede_senha: &AtomicUsize,
    autorizacao: &AtomicBool,
) {
    let _ = conexao.set_nonblocking(false);
    let _ = conexao.set_nodelay(true);
    let _ = conexao.set_read_timeout(Some(Duration::from_secs(20)));
    let Some((cabeca, ja_lido)) = ler_cabeca(&mut conexao) else {
        return;
    };
    let mut linhas = cabeca.split("\r\n");
    let primeira = linhas.next().unwrap_or("");
    let mut partes = primeira.split(' ');
    let metodo = partes.next().unwrap_or("");
    let caminho = partes.next().unwrap_or("");
    let cabecalhos: Vec<&str> = linhas.collect();
    let tamanho_pedido = cabecalhos
        .iter()
        .find_map(|l| {
            let (nome, valor) = l.split_once(':')?;
            if nome.trim().eq_ignore_ascii_case("content-length") {
                valor.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);

    match (metodo, caminho) {
        ("GET", "/ok") => {
            pedidos_em_ok.fetch_add(1, Ordering::SeqCst);
            responde(&mut conexao, "200 OK", "", &corpo_do_ok());
        }
        ("GET", "/redireciona") => {
            responde(&mut conexao, "302 Found", "Location: /ok\r\n", b"");
        }
        ("POST", "/recebe") => {
            let sha = sha_do_corpo(&mut conexao, &ja_lido, tamanho_pedido);
            responde(&mut conexao, "200 OK", "", sha.as_bytes());
        }
        ("GET", "/lento") => {
            let cabeca =
                "HTTP/1.1 200 OK\r\nContent-Length: 104857600\r\nConnection: close\r\n\r\n";
            if conexao.write_all(cabeca.as_bytes()).is_err() {
                return;
            }
            let pedaco = [0x41u8; 1024];
            while !parar.load(Ordering::SeqCst) {
                if conexao.write_all(&pedaco).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        ("GET", "/mudo") => mudo(conexao, parar),
        ("POST", "/nao-le") => segura_sem_ler(parar),
        ("GET", "/cortado") => {
            let cabeca = "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n";
            let _ = conexao.write_all(cabeca.as_bytes());
            let _ = conexao.write_all(&[0x42u8; 500]);
        }
        ("GET", "/sem-tamanho") => {
            let _ = conexao.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
            let _ = conexao.write_all(&[0x43u8; 5000]);
        }
        ("GET", "/em-blocos") => {
            let _ = manda_em_blocos(&mut conexao);
        }
        ("GET", "/em-blocos-cortado") => {
            let _ = manda_em_blocos_cortado(&mut conexao);
        }
        ("GET", "/grande") => {
            let _ = manda_grande(&mut conexao);
        }
        ("GET", "/cabecalhos") => {
            responde(&mut conexao, "200 OK", "", cabeca.as_bytes());
        }
        ("POST", "/recusa") => {
            responde(&mut conexao, "413 Payload Too Large", "", b"");
        }
        ("GET", "/pede-senha") => {
            pedidos_em_pede_senha.fetch_add(1, Ordering::SeqCst);
            let com_autorizacao = cabecalhos.iter().any(|l| {
                l.split_once(':')
                    .is_some_and(|(nome, _)| nome.trim().eq_ignore_ascii_case("authorization"))
            });
            if com_autorizacao {
                autorizacao.store(true, Ordering::SeqCst);
            }
            responde(
                &mut conexao,
                "401 Unauthorized",
                "WWW-Authenticate: Negotiate\r\nWWW-Authenticate: NTLM\r\n",
                b"",
            );
        }
        _ => responde(&mut conexao, "404 Not Found", "", b""),
    }
}

/// Um bloco no formato chunked: tamanho em hexadecimal, `\r\n`, dados e `\r\n`.
fn escreve_bloco(conexao: &mut TcpStream, bloco: &[u8]) -> io::Result<()> {
    conexao.write_all(format!("{:x}\r\n", bloco.len()).as_bytes())?;
    conexao.write_all(bloco)?;
    conexao.write_all(b"\r\n")
}

/// `GET /em-blocos`: [`corpo_em_blocos`] em blocos de 1 byte, 1 000, 100 000, pausa de 300 ms e
/// o resto; depois o bloco final de tamanho zero.
fn manda_em_blocos(conexao: &mut TcpStream) -> io::Result<()> {
    conexao.write_all(CABECA_EM_BLOCOS.as_bytes())?;
    let corpo = corpo_em_blocos();
    let mut resto: &[u8] = &corpo;
    for tamanho in [1usize, 1_000, 100_000] {
        let (bloco, depois) = resto.split_at(tamanho);
        escreve_bloco(conexao, bloco)?;
        resto = depois;
    }
    thread::sleep(Duration::from_millis(300));
    escreve_bloco(conexao, resto)?;
    conexao.write_all(b"0\r\n\r\n")
}

/// `GET /em-blocos-cortado`: um bloco inteiro de 1 000 bytes, e a conexão fecha sem o bloco final.
fn manda_em_blocos_cortado(conexao: &mut TcpStream) -> io::Result<()> {
    conexao.write_all(CABECA_EM_BLOCOS.as_bytes())?;
    let bloco: Vec<u8> = (0..1000u64).map(padrao).collect();
    escreve_bloco(conexao, &bloco)
}

/// `GET /grande`: [`TAMANHO_DO_GRANDE`] bytes do [`Padrao`], em pedaços de 64 KB.
fn manda_grande(conexao: &mut TcpStream) -> io::Result<()> {
    let cabeca = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {TAMANHO_DO_GRANDE}\r\nConnection: close\r\n\r\n"
    );
    conexao.write_all(cabeca.as_bytes())?;
    let mut corpo = Padrao::novo(TAMANHO_DO_GRANDE);
    let mut pedaco = vec![0u8; 64 * 1024];
    loop {
        let n = corpo.read(&mut pedaco)?;
        if n == 0 {
            return Ok(());
        }
        conexao.write_all(&pedaco[..n])?;
    }
}

/// Segura a conexão sem ler nada. Sai ao parar ou em 20 s. Só dorme, para não consumir o corpo.
fn segura_sem_ler(parar: &AtomicBool) {
    let inicio = Instant::now();
    while !parar.load(Ordering::SeqCst) && inicio.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(50));
    }
}

/// Segura a conexão sem responder. Sai quando o cliente fecha, ao parar ou em 20 s.
fn mudo(mut conexao: TcpStream, parar: &AtomicBool) {
    let _ = conexao.set_read_timeout(Some(Duration::from_millis(50)));
    let inicio = Instant::now();
    let mut lixo = [0u8; 64];
    while !parar.load(Ordering::SeqCst) && inicio.elapsed() < Duration::from_secs(20) {
        match conexao.read(&mut lixo) {
            Ok(0) => return,
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
    }
}

/// Lê até a linha em branco da cabeça. Devolve a cabeça (com a linha em branco) e o que já veio
/// do corpo. `None` se a cabeça passar do limite ou a conexão cair antes.
fn ler_cabeca(conexao: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut lido: Vec<u8> = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        if let Some(fim) = lido.windows(4).position(|w| w == b"\r\n\r\n") {
            let corpo = lido.split_off(fim + 4);
            return Some((String::from_utf8_lossy(&lido).into_owned(), corpo));
        }
        if lido.len() > LIMITE_DA_CABECA {
            return None;
        }
        match conexao.read(&mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(n) => lido.extend_from_slice(&buf[..n]),
        }
    }
}

/// sha256 do corpo de `POST /recebe`: lê exatamente `tamanho` bytes.
fn sha_do_corpo(conexao: &mut TcpStream, ja_lido: &[u8], tamanho: usize) -> String {
    let mut hash = Sha256::new();
    let inicial = ja_lido.len().min(tamanho);
    hash.update(&ja_lido[..inicial]);
    let mut lidos = inicial;
    let mut buf = vec![0u8; 64 * 1024];
    while lidos < tamanho {
        let quer = (tamanho - lidos).min(buf.len());
        match conexao.read(&mut buf[..quer]) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                hash.update(&buf[..n]);
                lidos += n;
            }
        }
    }
    hex(hash.finalize().as_slice())
}

fn responde(conexao: &mut TcpStream, status: &str, extra: &str, corpo: &[u8]) {
    let cabeca = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
        corpo.len()
    );
    let _ = conexao.write_all(cabeca.as_bytes());
    let _ = conexao.write_all(corpo);
}
