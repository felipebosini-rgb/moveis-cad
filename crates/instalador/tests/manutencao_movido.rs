//! R1: a desinstalação elevada tira o `manutencao.exe` da pasta da instalação (`processo::mover_imagem`)
//! antes da transação. Se a desinstalação não terminar com sucesso, o executável volta
//! (`processo::devolver_imagem`), antes do erro aparecer. Só a cópia de um sucesso se apaga.

mod comum;

use std::fs;

use comum::Cenario;
use instalador::Codigo;
use instalador::processo::{AcaoNaImagem, Imagem, acao_ao_terminar, devolver_imagem, mover_imagem};
use instalador::transacao::Injecao;

/// Move o `manutencao.exe` do cenário para uma pasta privada irmã da instalação, como a janela faz.
fn mover(c: &Cenario, semente: &str) -> (Imagem, std::path::PathBuf) {
    let mut imagem = Imagem::nova(c.caminho("manutencao.exe"));
    let privada = c
        .pasta
        .parent()
        .unwrap()
        .join(format!(".desinstalador-{semente}"));
    mover_imagem(&mut imagem, &privada).unwrap();
    assert!(imagem.movida());
    assert!(!c.existe("manutencao.exe"));
    (imagem, privada)
}

/// Programa em uso: a desinstalação falha antes de tirar qualquer coisa. O executável volta à
/// instalação antes do erro, e a pasta privada sai.
#[test]
fn programa_em_uso_devolve_o_manutencao_antes_do_erro() {
    let c = Cenario::instalado_com_dados_do_usuario();
    let (mut imagem, privada) = mover(&c, "0000000000000001");

    c.sistema.marcar_em_uso(&c.caminho("axiordos-arq.exe"));
    let e = c.desinstalar(true, Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::ProgramaEmUso);

    // O que a janela faz em `Evento::Falhou`.
    assert_eq!(
        acao_ao_terminar(imagem.movida(), false),
        AcaoNaImagem::Devolver
    );
    devolver_imagem(&mut imagem).unwrap();

    assert!(c.existe("instalacao.json"), "a instalação continua");
    assert!(c.existe("manutencao.exe"), "o desinstalador volta à pasta");
    assert!(!privada.exists(), "a pasta privada sai");
}

/// Falha no meio da desinstalação (equivale a Cancelar ou a erro de disco): o desfazer repõe os
/// arquivos e a devolução repõe o `manutencao.exe`.
#[test]
fn falha_no_meio_devolve_o_manutencao() {
    let c = Cenario::instalado_com_dados_do_usuario();
    let (mut imagem, privada) = mover(&c, "0000000000000002");

    let e = c
        .desinstalar(
            true,
            Injecao {
                falhar_no_passo: Some(3),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(e.codigo, Codigo::FalhaInjetada);
    assert!(c.existe("axiordos-arq.exe"), "o desfazer repôs o programa");
    assert!(c.existe("instalacao.json"));

    assert_eq!(
        acao_ao_terminar(imagem.movida(), false),
        AcaoNaImagem::Devolver
    );
    devolver_imagem(&mut imagem).unwrap();

    assert!(c.existe("manutencao.exe"), "o desinstalador volta à pasta");
    assert!(!privada.exists());
}

/// Sucesso: a cópia movida fica para ser apagada ao sair, e não é devolvida.
#[test]
fn sucesso_deixa_a_copia_para_apagar_ao_sair() {
    let c = Cenario::instalado_com_dados_do_usuario();
    let (imagem, privada) = mover(&c, "0000000000000003");

    assert!(c.desinstalar(true, Injecao::default()).is_ok());
    assert!(!c.existe("instalacao.json"));
    assert_eq!(
        acao_ao_terminar(imagem.movida(), true),
        AcaoNaImagem::Apagar
    );
    assert!(
        privada.join("manutencao.exe").is_file(),
        "a cópia espera o processo sair"
    );
    let _ = fs::remove_dir_all(&privada);
}
