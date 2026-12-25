//! Arquivo preso por outro programa no Windows (antivírus, indexador, sincronização): se a
//! prisão passa logo, o salvar espera e grava; se fica de vez, o salvar dá erro e o arquivo
//! antigo continua inteiro. Cada caso roda com dois compartilhamentos: `0` (ninguém lê nem
//! substitui) e `FILE_SHARE_READ` (outros leem, mas não substituem). Só roda no Windows.
#![cfg(windows)]

mod comum;

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use arquivo::*;
use comum::*;

/// `FILE_SHARE_READ` do Windows: enquanto o arquivo está aberto, outros podem ler, mas não
/// substituí-lo nem apagá-lo. É o caso de antivírus ou sincronizador que só lê.
const FILE_SHARE_READ: u32 = 1;

/// Outra thread prende o arquivo com o compartilhamento `compartilhar` (`share_mode`) e só o
/// solta quando recebe algo pelo remetente devolvido. Volta quando o arquivo já está preso.
fn prender(caminho: PathBuf, compartilhar: u32) -> (mpsc::Sender<()>, JoinHandle<()>) {
    let (preso_tx, preso_rx) = mpsc::channel();
    let (soltar_tx, soltar_rx) = mpsc::channel::<()>();
    let handle = std::thread::spawn(move || {
        let arquivo = OpenOptions::new()
            .read(true)
            .share_mode(compartilhar)
            .open(&caminho)
            .expect("prende o arquivo");
        preso_tx.send(()).expect("avisa que está preso");
        let _ = soltar_rx.recv();
        drop(arquivo);
    });
    preso_rx.recv().expect("o arquivo ficou preso");
    (soltar_tx, handle)
}

/// Preso por pouco tempo: o salvar espera o arquivo soltar e grava.
fn preso_por_pouco_tempo(compartilhar: u32) {
    let pasta = PastaTemp::nova("preso-pouco");
    let caminho = pasta.caminho("obra.axarq");
    let mut original = projeto_completo();
    renomear(&mut original, "Antigo");
    criar_arquivo(&caminho, &original, Configuracao::padrao());

    let mut a = aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("abre"));
    let registro = renomear(&mut a.projeto, "Novo");
    a.documento.registrar(&registro).expect("registra");

    let (soltar, preso) = prender(caminho.clone(), compartilhar);
    let soltador = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        soltar.send(()).expect("solta o arquivo");
    });
    a.documento
        .salvar(&a.projeto)
        .expect("preso por pouco tempo, o salvar espera e grava");
    soltador.join().expect("a thread de soltar termina");
    preso.join().expect("a thread de prender termina");

    let lido = Documento::abrir_somente_leitura(&caminho, Configuracao::padrao())
        .expect("abre depois de salvar");
    assert_eq!(lido.projeto.meta().nome, "Novo");
}

/// Preso de vez: o salvar dá erro e o arquivo antigo continua inteiro. `esperado` confere a
/// causa que o passo de troca devolve com este compartilhamento (cada um falha num disco
/// diferente, ver `gravar_definitivo` em `documento.rs`).
fn preso_de_vez(compartilhar: u32, esperado: impl Fn(&Erro) -> bool) {
    let pasta = PastaTemp::nova("preso-de-vez");
    let caminho = pasta.caminho("obra.axarq");
    let mut original = projeto_completo();
    renomear(&mut original, "Antigo");
    criar_arquivo(&caminho, &original, Configuracao::padrao());

    let mut a = aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("abre"));
    let registro = renomear(&mut a.projeto, "Novo");
    a.documento.registrar(&registro).expect("registra");

    let (soltar, preso) = prender(caminho.clone(), compartilhar);
    let erro = match a.documento.salvar(&a.projeto) {
        Ok(_) => panic!("preso de vez, o salvar tem de dar erro"),
        Err(e) => e,
    };
    assert!(esperado(&erro), "o erro não é o esperado: {erro:?}");
    soltar.send(()).expect("solta o arquivo");
    preso.join().expect("a thread de prender termina");

    let antigo = Documento::abrir_somente_leitura(&caminho, Configuracao::padrao())
        .expect("abre depois de soltar");
    assert_eq!(antigo.projeto.meta().nome, "Antigo");
    drop(antigo);

    a.documento
        .salvar(&a.projeto)
        .expect("solto, o salvar dá certo");
    let novo =
        Documento::abrir_somente_leitura(&caminho, Configuracao::padrao()).expect("abre o salvo");
    assert_eq!(novo.projeto.meta().nome, "Novo");
}

#[test]
fn arquivo_preso_por_pouco_tempo_salva_assim_mesmo() {
    preso_por_pouco_tempo(0);
}

#[test]
fn arquivo_preso_por_pouco_tempo_com_leitura_compartilhada_salva_assim_mesmo() {
    preso_por_pouco_tempo(FILE_SHARE_READ);
}

/// Sem compartilhamento, a conferência do definitivo nem consegue ler o arquivo: falha a
/// leitura (`Operacao::Ler`).
#[test]
fn arquivo_preso_de_vez_da_erro_e_guarda_o_antigo() {
    preso_de_vez(0, |e| {
        matches!(
            e,
            Erro::Gravacao { passo: PassoGravacao::Trocar, causa }
                if matches!(**causa, Erro::Io { operacao: Operacao::Ler, .. })
        )
    });
}

/// Com leitura compartilhada, a leitura passa e falha a troca do `rename`
/// (`Operacao::Renomear`).
#[test]
fn arquivo_preso_de_vez_com_leitura_compartilhada_da_erro_e_guarda_o_antigo() {
    preso_de_vez(FILE_SHARE_READ, |e| {
        matches!(
            e,
            Erro::Gravacao { passo: PassoGravacao::Trocar, causa }
                if matches!(**causa, Erro::Io { operacao: Operacao::Renomear, .. })
        )
    });
}
