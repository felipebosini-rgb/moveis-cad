//! O papel do filho: ler o `.rvt` do pedido, gravar a resposta e sair. Não abre janela, não lê a configuração
//! e não mexe em mais nada.
//!
//! Ele só começa depois de receber um byte pela entrada padrão, que o pai manda quando o teto de memória já
//! está valendo. A entrada continua aberta enquanto o pai existe: quando ela fecha, o programa sumiu, e o filho
//! se encerra.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::process::exit;
use std::time::Duration;

use leitor_rvt::Leitura;

use super::mensagem::{self, NaoEscreveu, PEDIDO_MAXIMO, Pedido};
use super::pasta::{PEDIDO, RESPOSTA, e_nome_de_leitura};
use super::versao::versao;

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
/// As vigias não puderam ser ligadas (o sistema não deu a thread). Nada foi lido.
pub const NAO_PREPAROU: i32 = 6;
/// O relatório passou do tamanho que a resposta aceita.
pub const RELATORIO_GRANDE: i32 = 7;

/// Antes do código de erro do sistema, numa linha da saída de erro: o código de saída do processo é pequeno
/// demais para levar os dois.
const RELATO: &str = "axiordos-erro-do-sistema=";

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
    atender_com(pasta, vigiar)
}

/// Como [`atender`], com outro jeito de ligar as vigias (os testes o fazem falhar).
pub fn atender_com(pasta: &Path, vigiar: impl FnOnce(Duration) -> io::Result<()>) -> i32 {
    let Some(pedido) = pedido_da_pasta(pasta) else {
        return PEDIDO_INVALIDO;
    };
    if !esperar_o_comeco() {
        return PEDIDO_INVALIDO;
    }
    // Sem as vigias o filho poderia sobrar: melhor não ler.
    if let Err(erro) = vigiar(pedido.prazo) {
        relatar(&erro);
        return NAO_PREPAROU;
    }
    responder(pasta, &ler(&pedido.caminho))
}

/// Lê o projeto. A versão que o programa não aceita é recusada antes da leitura completa, que pode levar
/// minutos. Sem o ano, a leitura segue: ela diz o motivo, ou o ano no relatório.
fn ler(caminho: &Path) -> Result<Leitura, leitor_rvt::Erro> {
    let opcoes = leitor_rvt::Opcoes::default();
    match leitor_rvt::ano_do_arquivo(caminho, &opcoes) {
        Some(ano) if versao(ano).is_none() => Err(leitor_rvt::Erro::VersaoNaoLida { ano }),
        _ => leitor_rvt::ler_arquivo(caminho, &opcoes),
    }
}

/// Grava a resposta e devolve o código de saída.
pub fn responder(pasta: &Path, resultado: &Result<Leitura, leitor_rvt::Erro>) -> i32 {
    let arquivo = match criar_resposta(pasta) {
        Ok(arquivo) => arquivo,
        Err(erro) => {
            relatar(&erro);
            return NAO_GRAVOU;
        }
    };
    let escrita = mensagem::escrever(&mut BufWriter::new(&arquivo), resultado);
    match escrita {
        Ok(()) => RESPONDEU,
        Err(NaoEscreveu::RelatorioGrande) => RELATORIO_GRANDE,
        Err(NaoEscreveu::Sistema(erro)) => {
            // Com o disco cheio, o relato só cabe depois de soltar o que se gravou.
            let _ = arquivo.set_len(0);
            relatar(&erro);
            NAO_GRAVOU
        }
    }
}

/// Deixa para o pai o código de erro do sistema. Só o número: o texto pode ter um caminho.
fn relatar(erro: &io::Error) {
    if let Some(codigo) = erro.raw_os_error() {
        let _ = writeln!(io::stderr(), "{RELATO}{codigo}");
    }
}

/// O código que o filho deixou na saída de erro dele.
pub fn codigo_relatado(erros: &str) -> Option<i32> {
    erros
        .lines()
        .rev()
        .find_map(|linha| linha.strip_prefix(RELATO)?.parse().ok())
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
