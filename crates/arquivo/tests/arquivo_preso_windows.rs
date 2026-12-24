//! Arquivo preso por outro programa no Windows (antivírus, indexador, sincronização): se a
//! prisão passa logo, o salvar espera e grava; se fica de vez, o salvar dá erro e o arquivo
//! antigo continua inteiro. Só roda no Windows.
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

/// Outra thread prende o arquivo (sem compartilhar a leitura, `share_mode(0)`) e só o solta
/// quando recebe algo pelo remetente devolvido. Volta quando o arquivo já está preso.
fn prender(caminho: PathBuf) -> (mpsc::Sender<()>, JoinHandle<()>) {
    let (preso_tx, preso_rx) = mpsc::channel();
    let (soltar_tx, soltar_rx) = mpsc::channel::<()>();
    let handle = std::thread::spawn(move || {
        let arquivo = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&caminho)
            .expect("prende o arquivo");
        preso_tx.send(()).expect("avisa que está preso");
        let _ = soltar_rx.recv();
        drop(arquivo);
    });
    preso_rx.recv().expect("o arquivo ficou preso");
    (soltar_tx, handle)
}

#[test]
fn arquivo_preso_por_pouco_tempo_salva_assim_mesmo() {
    let pasta = PastaTemp::nova("preso-pouco");
    let caminho = pasta.caminho("obra.axarq");
    let mut original = projeto_completo();
    renomear(&mut original, "Antigo");
    criar_arquivo(&caminho, &original, Configuracao::padrao());

    let mut a = aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("abre"));
    let registro = renomear(&mut a.projeto, "Novo");
    a.documento.registrar(&registro).expect("registra");

    let (soltar, preso) = prender(caminho.clone());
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

#[test]
fn arquivo_preso_de_vez_da_erro_e_guarda_o_antigo() {
    let pasta = PastaTemp::nova("preso-de-vez");
    let caminho = pasta.caminho("obra.axarq");
    let mut original = projeto_completo();
    renomear(&mut original, "Antigo");
    criar_arquivo(&caminho, &original, Configuracao::padrao());

    let mut a = aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("abre"));
    let registro = renomear(&mut a.projeto, "Novo");
    a.documento.registrar(&registro).expect("registra");

    let (soltar, preso) = prender(caminho.clone());
    let resultado = a.documento.salvar(&a.projeto);
    assert!(resultado.is_err(), "preso de vez, o salvar tem de dar erro");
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
