//! Proteções do motor contra projetos `.axarq` do usuário e contra links dentro da pasta de
//! instalação (revisão do PR 1, B1 e B2). Cada teste descreve o comportamento correto.

#[path = "comum/mod.rs"]
mod comum;

use std::fs;

use comum::{Cenario, pacote, pacote_v1, pacote_v2};
use instalador::Pacote;
use instalador::instalacao::{ArquivoInstalado, Instalacao};
use instalador::pacote::{NOME_PROGRAMA, validar_caminho_relativo};
use instalador::transacao::Injecao;

/// Um pacote 0.1.0 que traz um projeto `.axarq` (o exemplo de fábrica).
fn pacote_com_exemplo(versao: &str, exe: &str) -> Vec<u8> {
    pacote(
        versao,
        &[(
            "programa",
            true,
            &[
                (NOME_PROGRAMA, exe),
                ("exemplos/cozinha.axarq", "exemplo de fábrica"),
            ],
        )],
    )
}

/// B1 (sonda s1): um pacote com `.axarq` é recusado. O exemplo que o usuário salvar por cima
/// nunca é trocado pela atualização.
#[test]
fn s1_pacote_com_axarq_e_recusado_e_atualizar_preserva_o_projeto_do_usuario() {
    assert!(Pacote::abrir(pacote_com_exemplo("0.1.0", "EXE v1")).is_err());
    assert!(validar_caminho_relativo("exemplos/cozinha.axarq").is_err());
    assert!(validar_caminho_relativo("exemplos/COZINHA.AXARQ").is_err());
    assert!(validar_caminho_relativo("obra.AxArQ").is_err());

    let c = Cenario::instalado();
    // O usuário cria o projeto dentro da pasta do programa (o arquivo não está no registro).
    fs::create_dir_all(c.caminho("exemplos")).unwrap();
    fs::write(c.caminho("exemplos/cozinha.axarq"), "TRABALHO DO USUÁRIO").unwrap();
    c.atualizar(&pacote_v2(), Injecao::default())
        .expect("atualiza");
    assert_eq!(
        fs::read_to_string(c.caminho("exemplos/cozinha.axarq")).unwrap(),
        "TRABALHO DO USUÁRIO",
        "o trabalho do usuário foi trocado ou apagado"
    );
    assert!(
        !c.pasta.join(".instalador-anterior").exists(),
        "nem cópia sobrou"
    );
}

/// B1 (sonda s1b): um registro que lista um `.axarq` é recusado antes de qualquer alteração.
#[test]
fn s1b_registro_com_axarq_e_recusado_sem_tocar_no_projeto() {
    let c = Cenario::instalado();
    fs::create_dir_all(c.caminho("exemplos")).unwrap();
    fs::write(c.caminho("exemplos/cozinha.axarq"), "TRABALHO DO USUÁRIO").unwrap();
    let mut reg = Instalacao::ler(&c.pasta).unwrap().unwrap();
    reg.arquivos.push(ArquivoInstalado {
        caminho: "exemplos/cozinha.axarq".into(),
        tamanho: 1,
        sha256: "0".repeat(64),
    });
    fs::write(c.pasta.join("instalacao.json"), reg.para_bytes()).unwrap();
    assert!(c.atualizar(&pacote_v2(), Injecao::default()).is_err());
    assert_eq!(
        fs::read_to_string(c.caminho("exemplos/cozinha.axarq")).unwrap(),
        "TRABALHO DO USUÁRIO"
    );
}

/// B1 (sonda s1c): reparar não repõe nem troca um `.axarq` do usuário.
#[test]
fn s1c_reparar_nao_toca_no_axarq_do_usuario() {
    let c = Cenario::instalado();
    fs::create_dir_all(c.caminho("exemplos")).unwrap();
    fs::write(c.caminho("exemplos/cozinha.axarq"), "TRABALHO DO USUÁRIO").unwrap();
    c.reparar(&pacote_v1(), Injecao::default()).expect("repara");
    assert_eq!(
        fs::read_to_string(c.caminho("exemplos/cozinha.axarq")).unwrap(),
        "TRABALHO DO USUÁRIO"
    );
}

/// B2 (sonda s3): `ajuda` é um link para `Documentos`. Desinstalar recusa tudo e não apaga nada
/// fora da pasta.
#[cfg(unix)]
#[test]
fn s3_link_dentro_da_pasta_recusa_desinstalar_sem_tocar_fora() {
    let c = Cenario::instalado();
    let docs = c.usuario.join("Documentos");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("leia.txt"), "texto do usuário").unwrap();
    fs::remove_file(c.caminho("ajuda/leia.txt")).unwrap();
    fs::remove_dir(c.caminho("ajuda")).unwrap();
    std::os::unix::fs::symlink(&docs, c.caminho("ajuda")).unwrap();

    assert!(c.desinstalar(false, Injecao::default()).is_err());
    assert_eq!(
        fs::read_to_string(docs.join("leia.txt")).unwrap(),
        "texto do usuário"
    );
    assert!(
        c.pasta.join("instalacao.json").exists(),
        "a instalação não deveria sair"
    );
}

/// B2 (sonda s3b): o mesmo link, com reparar. O arquivo fora da pasta não é trocado.
#[cfg(unix)]
#[test]
fn s3b_link_dentro_da_pasta_recusa_reparar_sem_sobrescrever_fora() {
    let c = Cenario::instalado();
    let docs = c.usuario.join("Documentos");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("leia.txt"), "texto do usuário").unwrap();
    fs::remove_file(c.caminho("ajuda/leia.txt")).unwrap();
    fs::remove_dir(c.caminho("ajuda")).unwrap();
    std::os::unix::fs::symlink(&docs, c.caminho("ajuda")).unwrap();

    assert!(c.reparar(&pacote_v1(), Injecao::default()).is_err());
    assert_eq!(
        fs::read_to_string(docs.join("leia.txt")).unwrap(),
        "texto do usuário"
    );
}

/// B2: atualizar também recusa antes de mexer quando um arquivo novo cairia por dentro de um link.
#[cfg(unix)]
#[test]
fn atualizar_recusa_link_no_caminho_de_arquivo_novo() {
    let c = Cenario::instalado();
    let docs = c.usuario.join("Documentos");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("leia.txt"), "texto do usuário").unwrap();
    fs::remove_file(c.caminho("ajuda/leia.txt")).unwrap();
    fs::remove_dir(c.caminho("ajuda")).unwrap();
    std::os::unix::fs::symlink(&docs, c.caminho("ajuda")).unwrap();

    assert!(c.atualizar(&pacote_v2(), Injecao::default()).is_err());
    assert_eq!(
        fs::read_to_string(docs.join("leia.txt")).unwrap(),
        "texto do usuário"
    );
    assert!(
        !docs.join("novo.txt").exists(),
        "nada novo foi escrito fora da pasta"
    );
}

/// B2: se a própria pasta de instalação for um link, nada é tocado.
#[cfg(unix)]
#[test]
fn pasta_raiz_que_e_link_recusa_desinstalar() {
    let c = Cenario::instalado();
    let real = c.raiz.path().join("real");
    fs::rename(&c.pasta, &real).unwrap();
    std::os::unix::fs::symlink(&real, &c.pasta).unwrap();

    assert!(c.desinstalar(false, Injecao::default()).is_err());
    assert!(
        real.join(NOME_PROGRAMA).exists(),
        "o programa real foi apagado pelo link"
    );
    assert!(real.join("instalacao.json").exists());
}
