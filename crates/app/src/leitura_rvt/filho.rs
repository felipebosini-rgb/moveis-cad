//! O papel do filho: ler o `.rvt` do pedido, gravar a resposta e sair. Não abre janela, não lê a configuração
//! e não mexe em mais nada.
//!
//! Ele só começa depois de receber um byte pela entrada padrão, que o pai manda quando o teto de memória já
//! está valendo. A entrada continua aberta enquanto o pai existe: quando ela fecha, o programa sumiu, e o filho
//! se encerra.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read};
use std::path::Path;
use std::process::exit;
use std::time::Duration;

use super::mensagem::{self, PEDIDO_MAXIMO, Pedido};
use super::pasta::{PEDIDO, RESPOSTA, e_nome_de_leitura};

/// O argumento interno, sempre o primeiro, seguido da pasta da leitura. Não termina em `.axarq`, então não se
/// confunde com o arquivo que a associação do Windows passa.
pub const ARGUMENTO: &str = "--axiordos-interno-ler-revit";
/// O sinal do pai para começar.
pub const COMECE: u8 = b'C';

/// A resposta está gravada (com o projeto, ou com a recusa).
pub const RESPONDEU: i32 = 0;
/// Não há um pedido de verdade: alguém passou o argumento à mão. Nada foi lido nem gravado.
pub const PEDIDO_INVALIDO: i32 = 2;
/// A resposta não pôde ser gravada (disco cheio, por exemplo).
pub const NAO_GRAVOU: i32 = 3;
/// Passou do prazo do próprio filho.
pub const PASSOU_DO_PRAZO: i32 = 4;
/// A entrada padrão fechou: o programa que pediu a leitura sumiu.
pub const PROGRAMA_SUMIU: i32 = 5;

/// Se os argumentos do processo são os do filho, faz a leitura e devolve o código de saída. `None`: é o
/// programa normal. Tem que ser a primeira coisa do `main`.
pub fn desviar(argumentos: impl Iterator<Item = OsString>) -> Option<i32> {
    let mut argumentos = argumentos.skip(1);
    if argumentos.next()? != OsStr::new(ARGUMENTO) {
        return None;
    }
    Some(match (argumentos.next(), argumentos.next()) {
        (Some(pasta), None) => atender(Path::new(&pasta)),
        _ => PEDIDO_INVALIDO,
    })
}

/// Atende o pedido da pasta e devolve o código de saída.
pub fn atender(pasta: &Path) -> i32 {
    let Some(pedido) = pedido_da_pasta(pasta) else {
        return PEDIDO_INVALIDO;
    };
    if !esperar_o_comeco() {
        return PEDIDO_INVALIDO;
    }
    // Sem as vigias o filho poderia sobrar: melhor não ler.
    if vigiar(pedido.prazo).is_err() {
        return NAO_GRAVOU;
    }
    let resultado = leitor_rvt::ler_arquivo(&pedido.caminho, &leitor_rvt::Opcoes::default());
    let gravou = criar_resposta(pasta)
        .and_then(|arquivo| mensagem::escrever(&mut BufWriter::new(arquivo), &resultado));
    if gravou.is_ok() {
        RESPONDEU
    } else {
        NAO_GRAVOU
    }
}

/// O pedido, só se a pasta e o arquivo são mesmo os de uma leitura.
fn pedido_da_pasta(pasta: &Path) -> Option<Pedido> {
    if !e_nome_de_leitura(pasta.file_name()?) {
        return None;
    }
    let caminho = pasta.join(PEDIDO);
    let e_arquivo = |c: &Path| fs::symlink_metadata(c).is_ok_and(|m| m.is_file());
    if !e_arquivo(&caminho) {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(&caminho)
        .ok()?
        .take(PEDIDO_MAXIMO)
        .read_to_end(&mut bytes)
        .ok()?;
    Pedido::de_bytes(&bytes)
}

/// Nunca escreve por cima do que já existe.
pub fn criar_resposta(pasta: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(pasta.join(RESPOSTA))
}

/// Espera o byte do pai. `false` se a entrada fechou antes ou veio outra coisa.
pub fn esperar_o_comeco() -> bool {
    let mut byte = [0u8];
    io::stdin().read_exact(&mut byte).is_ok() && byte[0] == COMECE
}

/// Liga as duas vigias, que encerram o processo mesmo com a leitura ocupada: a do programa que sumiu e a do
/// prazo.
pub fn vigiar(prazo: Duration) -> io::Result<()> {
    std::thread::Builder::new()
        .name("vigia-do-programa".into())
        .spawn(|| {
            let mut lixo = [0u8; 64];
            loop {
                match io::stdin().read(&mut lixo) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            exit(PROGRAMA_SUMIU);
        })?;
    std::thread::Builder::new()
        .name("prazo-da-leitura".into())
        .spawn(move || {
            std::thread::sleep(prazo);
            exit(PASSOU_DO_PRAZO);
        })?;
    Ok(())
}
