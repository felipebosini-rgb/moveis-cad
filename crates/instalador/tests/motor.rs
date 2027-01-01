//! Os testes do motor (`transacao`) no Linux, com o sistema em memória e pastas temporárias.
//!
//! Regra número 1: em todas as operações, os arquivos do usuário (`projeto.axarq`,
//! `meu-arquivo.txt`, dentro da pasta, numa subpasta do programa e na configuração) continuam
//! intactos. Falhas e mortes em cada passo devolvem o disco e o sistema em memória ao estado de
//! antes.

mod comum;

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

use comum::{
    COPIA, Cenario, Foto, pacote, pacote_v1, pacote_v2, registro_da_versao, sem_andamento,
};
use instalador::diario::{NOME_DIARIO, NOME_TRAVA, PASTA_ANTERIOR};
use instalador::erro::{Codigo, Resultado};
use instalador::instalacao::Instalacao;
use instalador::local::Escopo;
use instalador::pacote::{COMPONENTE_CYCLES, NOME_PROGRAMA, Pacote};
use instalador::sistema::{PROGID, Sistema};
use instalador::transacao::{
    self, Andamento, Injecao, Relatorio, recuperar_com, recuperar_se_preciso,
    texto_de_componente_mantido,
};

/// O maior número de passos testado: um teto de segurança, o laço para antes disso.
const MAX_PASSOS: usize = 400;

fn falha_no(n: usize) -> Injecao {
    Injecao {
        falhar_no_passo: Some(n),
        ..Default::default()
    }
}

fn morte_depois_de(n: usize) -> Injecao {
    Injecao {
        morrer_no_passo: Some(n),
        ..Default::default()
    }
}

/// Nenhum resto do instalador (diário, `.instalador-novo`, `.instalador-anterior`, `.tmp`) pode
/// ficar na pasta depois de uma operação que deu certo ou que foi desfeita.
fn sem_restos(c: &Cenario) {
    let foto = Foto::de(c);
    for caminho in foto.arquivos.keys() {
        assert!(
            !caminho.split('/').any(|s| s.starts_with(".instalador")),
            "sobrou resto do instalador: {caminho}"
        );
    }
}

/// Repete a operação injetando falha no passo 1, 2, ... até ela dar certo. Cada falha tem de
/// devolver a erro certo e deixar o disco e o sistema iguais ao de antes. Devolve o número de
/// passos da operação.
fn falhas_em_cada_passo(
    preparar: impl Fn() -> Cenario,
    operar: impl Fn(&Cenario, Injecao) -> Resultado<Relatorio>,
) -> usize {
    for n in 1..=MAX_PASSOS {
        let c = preparar();
        let antes = Foto::de(&c);
        match operar(&c, falha_no(n)) {
            Ok(_) => {
                assert!(
                    n > 5,
                    "a operação tem poucos passos ({}), algo está errado",
                    n - 1
                );
                return n - 1;
            }
            Err(e) => {
                assert_eq!(e.codigo, Codigo::FalhaInjetada, "passo {n}: {e}");
                assert_eq!(
                    Foto::de(&c),
                    antes,
                    "passo {n}: o estado mudou depois da falha"
                );
            }
        }
    }
    panic!("a operação não terminou em {MAX_PASSOS} passos");
}

/// Repete a operação parando (morte simulada) depois do passo 1, 2, ... sem desfazer. Depois,
/// a recuperação tem de devolver o disco e o sistema ao estado de antes.
fn mortes_em_cada_passo(
    preparar: impl Fn() -> Cenario,
    operar: impl Fn(&Cenario, Injecao) -> Resultado<Relatorio>,
) -> usize {
    for n in 1..=MAX_PASSOS {
        let c = preparar();
        let antes = Foto::de(&c);
        match operar(&c, morte_depois_de(n)) {
            Ok(_) => {
                assert!(
                    n > 5,
                    "a operação tem poucos passos ({}), algo está errado",
                    n - 1
                );
                return n - 1;
            }
            Err(e) => {
                assert_eq!(e.codigo, Codigo::MorteSimulada, "passo {n}: {e}");
                assert!(
                    c.pasta.join(NOME_TRAVA).exists(),
                    "passo {n}: a morte deixa a trava no disco, como uma morte de verdade"
                );
                let recuperou = recuperar_com(&c.pasta, &c.sistema, &c.ambiente)
                    .unwrap_or_else(|e| panic!("passo {n}: recuperação falhou: {e}"));
                assert!(recuperou, "passo {n}: a recuperação devia achar o diário");
                assert_eq!(
                    Foto::de(&c),
                    antes,
                    "passo {n}: a recuperação não devolveu o estado"
                );
            }
        }
    }
    panic!("a operação não terminou em {MAX_PASSOS} passos");
}

fn instalado_pronto() -> Cenario {
    Cenario::instalado_com_dados_do_usuario()
}

#[test]
fn instalar_em_pasta_nova_cria_tudo_e_registra() {
    let c = Cenario::novo();
    let r = c
        .instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    assert_eq!(r.versao, "0.1.0");
    assert_eq!(
        r.arquivos, 6,
        "4 do programa, 1 do cycles e o manutencao.exe"
    );

    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v1");
    assert_eq!(c.texto("dados/tabela.bin"), "tabela v1");
    assert_eq!(c.texto("ajuda/leia.txt"), "leia v1");
    assert_eq!(c.texto("cycles/motor.dll"), "motor v1");
    assert_eq!(c.texto("manutencao.exe"), COPIA);

    assert_eq!(registro_da_versao(&c).as_deref(), Some("0.1.0"));
    let entrada = c.sistema.registro_ler(Escopo::SoParaMim).unwrap().unwrap();
    assert!(entrada.desinstalar.contains("--acao desinstalar"));
    assert_eq!(
        c.sistema
            .associacao_ler(Escopo::SoParaMim)
            .unwrap()
            .as_deref(),
        Some(PROGID)
    );
    assert!(c.atalho_menu().is_file(), "atalho do Menu Iniciar");
    assert!(c.atalho_area().is_file(), "atalho da área de trabalho");

    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert_eq!(registro.arquivos.len(), 6);
    sem_restos(&c);

    // Uma segunda instalação na mesma pasta é recusada, e nada muda.
    let antes = Foto::de(&c);
    let e = c.instalar(&pacote_v1(), Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::Versao);
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn instalar_recusa_pasta_com_arquivos_do_usuario_sem_mexer() {
    let c = Cenario::novo();
    fs::create_dir_all(&c.pasta).unwrap();
    fs::write(c.pasta.join("projeto.axarq"), "do usuario").unwrap();
    let antes = Foto::de(&c);
    let e = c.instalar(&pacote_v1(), Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::PastaOcupada);
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn instalar_recusa_sem_espaco_antes_de_mexer() {
    let c = Cenario::novo();
    c.sistema.espaco.set(1024);
    let antes = Foto::de(&c);
    let e = c.instalar(&pacote_v1(), Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::SemEspaco);
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn instalar_so_o_obrigatorio_deixa_o_cycles_de_fora() {
    let c = Cenario::novo();
    let mut pac = Pacote::abrir(pacote_v1()).unwrap();
    let mut pedido = c.pedido_instalar(false, false);
    pedido.atalho_area = false;
    let r = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::instalar(ctx, &pedido, &mut pac, &c.copia)
        })
        .unwrap();
    assert_eq!(r.arquivos, 5);
    assert!(!c.existe("cycles/motor.dll"));
    assert!(
        c.sistema
            .associacao_ler(Escopo::SoParaMim)
            .unwrap()
            .is_none()
    );
    assert!(!c.atalho_area().exists());
}

#[test]
fn atualizar_troca_acrescenta_e_remove_sem_tocar_no_usuario() {
    let c = instalado_pronto();
    let r = c
        .atualizar(&pacote_v2(), Injecao::default())
        .expect("atualização");
    assert_eq!(r.versao, "0.2.0");

    // Troca.
    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v2");
    assert_eq!(c.texto("dados/tabela.bin"), "tabela v2");
    assert_eq!(c.texto("cycles/motor.dll"), "motor v2");
    // Igual (não mudou no pacote).
    assert_eq!(c.texto("ajuda/leia.txt"), "leia v1");
    // Acrescenta, inclusive uma pasta nova.
    assert_eq!(c.texto("ajuda/novo.txt"), "novo");
    assert_eq!(c.texto("extra/mais.txt"), "mais");
    // Remove (a pasta fica porque tem arquivo do usuário).
    assert!(!c.existe("dados/antigo.txt"));
    assert!(c.existe("dados/meu-arquivo.txt"));

    assert_eq!(registro_da_versao(&c).as_deref(), Some("0.2.0"));
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert_eq!(registro.versao, "0.2.0");
    assert!(
        registro
            .arquivos
            .iter()
            .all(|a| a.caminho != "dados/antigo.txt")
    );
    assert!(
        registro
            .arquivos
            .iter()
            .any(|a| a.caminho == "extra/mais.txt")
    );

    c.conferir_arquivos_do_usuario();
    c.conferir_configuracao(false);
    sem_restos(&c);
}

#[test]
fn atualizar_com_o_mesmo_pacote_nao_muda_nenhum_arquivo_do_usuario() {
    let c = instalado_pronto();
    c.atualizar(&pacote_v1(), Injecao::default())
        .expect("atualização igual");
    c.conferir_arquivos_do_usuario();
    c.conferir_configuracao(false);
    sem_restos(&c);
}

#[test]
fn reparar_arquivo_apagado_e_alterado_volta_ao_estado_original() {
    let c = instalado_pronto();
    let instalado = Foto::de(&c);
    c.danificar();
    assert!(!c.existe("ajuda/leia.txt"));

    let r = c.reparar(&pacote_v1(), Injecao::default()).expect("reparo");
    assert_eq!(r.arquivos, 2, "o apagado e o alterado");
    assert_eq!(c.texto("ajuda/leia.txt"), "leia v1");
    assert_eq!(c.texto("dados/tabela.bin"), "tabela v1");
    assert!(c.atalho_area().is_file(), "o atalho apagado volta");
    assert_eq!(
        registro_da_versao(&c).as_deref(),
        Some("0.1.0"),
        "o registro do Windows volta"
    );

    // Tudo igual ao que era antes do dano (inclusive o registro e os atalhos).
    assert_eq!(Foto::de(&c), instalado);
    c.conferir_arquivos_do_usuario();
    sem_restos(&c);

    // Um segundo reparo não tem nada a fazer.
    let r = c
        .reparar(&pacote_v1(), Injecao::default())
        .expect("reparo sem trabalho");
    assert_eq!(r.arquivos, 0);
    assert_eq!(Foto::de(&c), instalado);
}

/// A versão 0.2.0 sem o motor da foto final: o programa muda e o `cycles/` não vem no pacote.
fn pacote_v2_sem_cycles() -> Vec<u8> {
    pacote(
        "0.2.0",
        &[(
            "programa",
            true,
            &[
                (NOME_PROGRAMA, "EXE v2"),
                ("dados/tabela.bin", "tabela v2"),
                ("ajuda/leia.txt", "leia v1"),
            ],
        )],
    )
}

#[test]
fn atualizar_sem_o_cycles_guarda_o_motor_e_desinstalar_leva_tudo() {
    let c = instalado_pronto();
    let r = c
        .atualizar(&pacote_v2_sem_cycles(), Injecao::default())
        .expect("atualização sem o motor");
    assert_eq!(r.versao, "0.2.0");

    // O motor fica com os arquivos que tinha, no disco e no registro, e o aviso diz isso.
    assert_eq!(c.texto("cycles/motor.dll"), "motor v1");
    assert!(
        r.avisos
            .contains(&texto_de_componente_mantido(COMPONENTE_CYCLES).to_string()),
        "{:?}",
        r.avisos
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert!(
        registro
            .componentes
            .contains(&COMPONENTE_CYCLES.to_string())
    );
    assert!(
        registro
            .arquivos
            .iter()
            .any(|a| a.caminho == "cycles/motor.dll")
    );
    // O programa foi atualizado do jeito normal.
    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v2");
    c.conferir_arquivos_do_usuario();

    // Desinstalar depois leva o motor guardado, e a pasta `cycles` some.
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(!c.existe("cycles/motor.dll"));
    assert!(!c.existe("cycles"), "pasta que ficou vazia sai");
    c.conferir_arquivos_do_usuario();
    sem_restos(&c);
}

/// Uma instalação sem o motor da foto final: só o programa, como o `instalar` sem `--com-cycles`.
fn instalado_sem_o_motor() -> Cenario {
    let c = Cenario::novo();
    let mut pac = Pacote::abrir(pacote_v1()).unwrap();
    let mut pedido = c.pedido_instalar(false, false);
    pedido.atalho_area = false;
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido, &mut pac, &c.copia)
    })
    .expect("instalação sem o motor");
    assert!(!c.existe("cycles/motor.dll"));
    c
}

#[test]
fn atualizar_com_cycles_pedido_adiciona_o_motor_da_versao_nova() {
    let c = instalado_sem_o_motor();
    let mut pac = Pacote::abrir(pacote_v2()).unwrap();
    let pedido = instalador::transacao::PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: vec![COMPONENTE_CYCLES.to_string()],
        remover_componentes: Vec::new(),
    };
    let r = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::atualizar(ctx, &pedido, &mut pac, &c.copia)
        })
        .expect("atualização com o motor");
    assert_eq!(r.versao, "0.2.0");
    // O motor entra com a versão do pacote, no disco e no registro; não vira aviso de componente mantido.
    assert_eq!(c.texto("cycles/motor.dll"), "motor v2");
    assert!(
        !r.avisos
            .contains(&texto_de_componente_mantido(COMPONENTE_CYCLES).to_string())
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert!(
        registro
            .componentes
            .contains(&COMPONENTE_CYCLES.to_string())
    );
    assert!(
        registro
            .arquivos
            .iter()
            .any(|a| a.caminho == "cycles/motor.dll")
    );
    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v2");
}

#[test]
fn atualizar_sem_pedir_o_cycles_nao_o_puxa() {
    // O pacote traz o motor e a instalação não tem: sem `--com-cycles`, ele não entra.
    let c = instalado_sem_o_motor();
    let r = c
        .atualizar(&pacote_v2(), Injecao::default())
        .expect("atualização sem pedir o motor");
    assert_eq!(r.versao, "0.2.0");
    assert!(!c.existe("cycles/motor.dll"));
    assert!(!c.existe("cycles"));
    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v2");
}

#[test]
fn desinstalar_sem_apagar_configuracao_so_tira_o_que_e_do_programa() {
    let c = instalado_pronto();
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");

    for relativo in [
        "axiordos-arq.exe",
        "dados/tabela.bin",
        "dados/antigo.txt",
        "ajuda/leia.txt",
        "cycles/motor.dll",
        "manutencao.exe",
        "instalacao.json",
    ] {
        assert!(!c.existe(relativo), "{relativo} devia ter saído");
    }
    assert!(!c.existe("ajuda"), "pasta que ficou vazia sai");
    assert!(!c.existe("cycles"), "pasta que ficou vazia sai");

    // O usuário fica com tudo o que é dele.
    c.conferir_arquivos_do_usuario();
    c.conferir_configuracao(false);
    assert!(c.sistema.registro_ler(Escopo::SoParaMim).unwrap().is_none());
    assert!(
        c.sistema
            .associacao_ler(Escopo::SoParaMim)
            .unwrap()
            .is_none()
    );
    assert!(!c.atalho_menu().exists());
    assert!(!c.atalho_area().exists());
    sem_restos(&c);
}

#[test]
fn desinstalar_apagando_configuracao_nunca_apaga_axarq() {
    let c = instalado_pronto();
    c.desinstalar(true, Injecao::default())
        .expect("desinstalação com configuração");
    c.conferir_arquivos_do_usuario();
    c.conferir_configuracao(true);
    assert!(!c.existe("axiordos-arq.exe"));
    sem_restos(&c);
}

/// Um cenário com a pasta do programa dentro da marca `Axiordos` (`Axiordos\Arq`), como na
/// instalação padrão. A pasta de cima passa a ser `Axiordos`, e não a `programa` do cenário comum.
fn cenario_na_marca() -> Cenario {
    let mut c = Cenario::novo();
    c.pasta = c
        .pasta
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("Axiordos")
        .join("Arq");
    c
}

fn instalado_na_marca() -> Cenario {
    let c = cenario_na_marca();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação de teste");
    c.colocar_arquivos_do_usuario();
    c.colocar_configuracao();
    c
}

#[test]
fn desinstalar_tira_a_pasta_da_marca_quando_fica_vazia() {
    let c = cenario_na_marca();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    let marca = c.pasta.parent().unwrap().to_path_buf();
    assert!(marca.is_dir(), "a instalação cria a pasta da marca");

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(!c.pasta.exists(), "a pasta do programa sai");
    assert!(
        !marca.exists(),
        "a marca Axiordos sai junto, porque ficou vazia"
    );
    sem_restos(&c);
}

#[test]
fn desinstalar_nao_mexe_no_que_o_usuario_tem_na_marca() {
    let c = cenario_na_marca();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    let marca = c.pasta.parent().unwrap().to_path_buf();
    let arquivo = marca.join("meu-arquivo.txt");
    fs::write(&arquivo, "do usuário").unwrap();

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(!c.pasta.exists(), "a pasta do programa sai");
    assert!(marca.is_dir(), "a marca tem coisa do usuário e fica");
    assert_eq!(fs::read_to_string(&arquivo).unwrap(), "do usuário");
    sem_restos(&c);
}

#[test]
fn desinstalar_deixa_a_pasta_de_cima_que_nao_e_da_marca() {
    let c = Cenario::novo();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    let de_cima = c.pasta.parent().unwrap().to_path_buf();

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(!c.pasta.exists(), "a pasta do programa sai");
    assert!(
        de_cima.is_dir(),
        "a pasta 'programa' não é da marca e continua"
    );
    sem_restos(&c);
}

#[test]
fn desinstalar_tira_a_marca_em_maiusculas_quando_fica_vazia() {
    let mut c = cenario_na_marca();
    c.pasta = c
        .pasta
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("AXIORDOS")
        .join("Arq");
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    let marca = c.pasta.parent().unwrap().to_path_buf();
    assert!(marca.is_dir(), "a instalação cria a marca em maiúsculas");

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(!c.pasta.exists(), "a pasta do programa sai");
    assert!(
        !marca.exists(),
        "a marca AXIORDOS sai junto, porque ficou vazia"
    );
    sem_restos(&c);
}

#[test]
fn desinstalar_deixa_a_marca_quando_sobra_arquivo_do_usuario_na_pasta_do_programa() {
    let c = cenario_na_marca();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    let marca = c.pasta.parent().unwrap().to_path_buf();
    let arquivo = c.caminho("projeto.axarq");
    fs::write(&arquivo, "projeto do usuário").unwrap();

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(
        c.pasta.is_dir(),
        "a pasta Arq fica: tem o arquivo do usuário"
    );
    assert!(marca.is_dir(), "a marca fica junto com a pasta Arq");
    assert_eq!(fs::read_to_string(&arquivo).unwrap(), "projeto do usuário");
    sem_restos(&c);
}

/// A marca é um link para uma pasta à parte, que tem o `Arq` dentro. Desinstalar não pode tirar o
/// link nem o alvo.
#[cfg(unix)]
#[test]
fn desinstalar_nao_mexe_na_marca_que_e_link() {
    let c = cenario_na_marca();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação");
    let marca = c.pasta.parent().unwrap().to_path_buf();
    let alvo = marca.parent().unwrap().join("alvo-da-marca");
    fs::rename(&marca, &alvo).unwrap();
    std::os::unix::fs::symlink(&alvo, &marca).unwrap();

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação");
    assert!(!c.pasta.exists(), "a pasta do programa sai");
    assert!(
        fs::symlink_metadata(&marca)
            .unwrap()
            .file_type()
            .is_symlink(),
        "o link da marca continua"
    );
    assert!(alvo.is_dir(), "o alvo do link continua");
}

#[test]
fn falha_em_cada_passo_na_marca_deixa_o_disco_como_estava() {
    let total = falhas_em_cada_passo(cenario_na_marca, |c, inj| c.instalar(&pacote_v1(), inj));
    println!("instalação na marca: {total} passos");
}

#[test]
fn falha_em_cada_passo_da_desinstalacao_na_marca_deixa_o_disco_como_estava() {
    let total = falhas_em_cada_passo(instalado_na_marca, |c, inj| c.desinstalar(true, inj));
    println!("desinstalação na marca: {total} passos");
}

#[test]
fn desinstalar_com_o_programa_em_uso_recusa_antes_de_mexer() {
    let c = instalado_pronto();
    c.sistema.marcar_em_uso(&c.caminho("axiordos-arq.exe"));
    let antes = Foto::de(&c);
    let e = c.desinstalar(true, Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::ProgramaEmUso);
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn atualizar_com_o_programa_em_uso_recusa_antes_de_mexer_em_qualquer_coisa() {
    let c = instalado_pronto();
    c.sistema.marcar_em_uso(&c.caminho("axiordos-arq.exe"));
    let antes = Foto::de(&c);
    let e = c.atualizar(&pacote_v2(), Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::ProgramaEmUso);
    assert_eq!(e.mensagem, "Feche o Axiordos Arq e tente de novo.");
    assert_eq!(Foto::de(&c), antes, "nada pode ter sido trocado");
    assert!(!c.existe("ajuda/novo.txt"));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn diario_ilegivel_impede_qualquer_operacao_e_nao_toca_em_nada() {
    let c = instalado_pronto();
    fs::write(c.pasta.join(NOME_DIARIO), "{ isto não é um diário").unwrap();
    let antes = Foto::de(&c);
    assert_eq!(
        c.atualizar(&pacote_v2(), Injecao::default())
            .unwrap_err()
            .codigo,
        Codigo::Recuperacao
    );
    assert_eq!(
        c.reparar(&pacote_v1(), Injecao::default())
            .unwrap_err()
            .codigo,
        Codigo::Recuperacao
    );
    assert_eq!(
        c.desinstalar(false, Injecao::default()).unwrap_err().codigo,
        Codigo::Recuperacao
    );
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn falha_em_cada_passo_da_instalacao_deixa_o_disco_como_estava() {
    let total = falhas_em_cada_passo(Cenario::novo, |c, inj| c.instalar(&pacote_v1(), inj));
    println!("instalação: {total} passos");
}

#[test]
fn falha_em_cada_passo_da_atualizacao_deixa_o_disco_como_estava() {
    let total = falhas_em_cada_passo(instalado_pronto, |c, inj| c.atualizar(&pacote_v2(), inj));
    println!("atualização: {total} passos");
}

#[test]
fn falha_em_cada_passo_do_reparo_deixa_o_disco_como_estava() {
    let total = falhas_em_cada_passo(
        || {
            let c = instalado_pronto();
            c.danificar();
            c
        },
        |c, inj| c.reparar(&pacote_v1(), inj),
    );
    println!("reparo: {total} passos");
}

#[test]
fn falha_em_cada_passo_da_desinstalacao_deixa_o_disco_como_estava() {
    let total = falhas_em_cada_passo(instalado_pronto, |c, inj| c.desinstalar(true, inj));
    println!("desinstalação: {total} passos");
}

#[test]
fn morte_em_cada_passo_da_instalacao_e_desfeita_pela_recuperacao() {
    let total = mortes_em_cada_passo(Cenario::novo, |c, inj| c.instalar(&pacote_v1(), inj));
    println!("instalação (morte): {total} passos");
}

#[test]
fn morte_em_cada_passo_da_atualizacao_e_desfeita_pela_recuperacao() {
    let total = mortes_em_cada_passo(instalado_pronto, |c, inj| c.atualizar(&pacote_v2(), inj));
    println!("atualização (morte): {total} passos");
}

#[test]
fn morte_em_cada_passo_do_reparo_e_desfeita_pela_recuperacao() {
    let total = mortes_em_cada_passo(
        || {
            let c = instalado_pronto();
            c.danificar();
            c
        },
        |c, inj| c.reparar(&pacote_v1(), inj),
    );
    println!("reparo (morte): {total} passos");
}

#[test]
fn morte_em_cada_passo_da_desinstalacao_e_desfeita_pela_recuperacao() {
    let total = mortes_em_cada_passo(instalado_pronto, |c, inj| c.desinstalar(true, inj));
    println!("desinstalação (morte): {total} passos");
}

#[test]
fn recuperar_se_preciso_desfaz_os_arquivos_depois_de_uma_morte() {
    // A função pública usa o sistema deste computador (no Linux, o em memória de `padrao()`),
    // então aqui só o disco é conferido: o registro do Windows é o da `recuperar_com` acima.
    let c = instalado_pronto();
    let antes = Foto::de(&c);
    let _ = c.atualizar(&pacote_v2(), morte_depois_de(7));
    assert!(c.pasta.join(NOME_DIARIO).exists(), "a morte deixa o diário");
    assert!(recuperar_se_preciso(&c.pasta).unwrap());
    assert_eq!(Foto::de(&c).arquivos, antes.arquivos);
    assert!(!c.pasta.join(PASTA_ANTERIOR).exists());
}

#[test]
fn cancelar_no_meio_da_instalacao_desfaz_tudo() {
    let c = Cenario::novo();
    let antes = Foto::de(&c);
    let cancelar = AtomicBool::new(false);
    let mut pac = Pacote::abrir(pacote_v1()).unwrap();
    let pedido = c.pedido_instalar(true, true);
    let mut andamento = |a: Andamento| {
        if a.etapa == "Registrando no Windows" {
            cancelar.store(true, Ordering::SeqCst);
        }
    };
    let e = c
        .rodar(Injecao::default(), Some(&cancelar), &mut andamento, |ctx| {
            transacao::instalar(ctx, &pedido, &mut pac, &c.copia)
        })
        .unwrap_err();
    assert_eq!(e.codigo, Codigo::Cancelado);
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn cancelar_no_meio_da_atualizacao_volta_a_versao_antiga() {
    let c = instalado_pronto();
    let antes = Foto::de(&c);
    let cancelar = AtomicBool::new(false);
    let mut pac = Pacote::abrir(pacote_v2()).unwrap();
    let pedido = instalador::transacao::PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: Vec::new(),
        remover_componentes: Vec::new(),
    };
    let mut andamento = |a: Andamento| {
        if a.etapa == "Trocando arquivos" {
            cancelar.store(true, Ordering::SeqCst);
        }
    };
    let e = c
        .rodar(Injecao::default(), Some(&cancelar), &mut andamento, |ctx| {
            transacao::atualizar(ctx, &pedido, &mut pac, &c.copia)
        })
        .unwrap_err();
    assert_eq!(e.codigo, Codigo::Cancelado);
    assert_eq!(Foto::de(&c), antes);
    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v1");
    assert_eq!(registro_da_versao(&c).as_deref(), Some("0.1.0"));
}

#[test]
fn o_andamento_passa_pelas_etapas_da_instalacao() {
    let c = Cenario::novo();
    let mut etapas: Vec<&'static str> = Vec::new();
    let mut andamento = |a: Andamento| {
        if etapas.last() != Some(&a.etapa) {
            etapas.push(a.etapa);
        }
    };
    let mut pac = Pacote::abrir(pacote_v1()).unwrap();
    let pedido = c.pedido_instalar(true, true);
    c.rodar(Injecao::default(), None, &mut andamento, |ctx| {
        transacao::instalar(ctx, &pedido, &mut pac, &c.copia)
    })
    .unwrap();
    assert_eq!(
        etapas,
        [
            "Conferindo o computador",
            "Copiando arquivos",
            "Registrando no Windows",
            "Criando atalhos",
            "Concluindo",
        ]
    );
}

#[test]
fn pacote_com_hash_errado_nao_deixa_rastro_na_instalacao() {
    // O manifesto diz um SHA-256 que não é o do conteúdo: a extração recusa e nada fica.
    let mut m = comum::manifesto(
        "0.1.0",
        &[("programa", true, &[("axiordos-arq.exe", "EXE v1")])],
    );
    m.componentes[0].arquivos[0].sha256 = instalador::pacote::sha256_hex(b"outro");
    let json = serde_json::to_vec(&m).unwrap();
    let pacote = comum::montar(
        &json,
        &[("programa", true, &[("axiordos-arq.exe", "EXE v1")])],
    );
    let c = Cenario::novo();
    let antes = Foto::de(&c);
    let e = c.instalar(&pacote, Injecao::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::PacoteInvalido);
    assert_eq!(Foto::de(&c), antes);
}

#[test]
fn a_sequencia_de_versoes_instala_atualiza_repara_e_desinstala() {
    // Um fluxo inteiro, do jeito que o usuário faria, com os arquivos dele sempre no lugar.
    let c = Cenario::novo();
    c.instalar(&pacote_v1(), Injecao::default()).unwrap();
    c.colocar_arquivos_do_usuario();
    c.colocar_configuracao();
    c.atualizar(&pacote_v2(), Injecao::default()).unwrap();
    c.danificar();
    c.reparar(&pacote_v2(), Injecao::default()).unwrap();
    c.conferir_arquivos_do_usuario();
    c.desinstalar(true, Injecao::default()).unwrap();
    c.conferir_arquivos_do_usuario();
    c.conferir_configuracao(true);
    assert!(!c.existe("axiordos-arq.exe"));
    sem_restos(&c);
}

#[test]
fn diario_temporario_de_queda_de_energia_nao_trava_a_proxima_operacao() {
    // Uma queda de energia na primeira gravação do diário deixa só o temporário. A pasta não
    // pode ficar "ocupada" por causa dele: a próxima instalação tem de funcionar.
    let c = Cenario::novo();
    fs::create_dir_all(&c.pasta).unwrap();
    fs::write(c.pasta.join(".instalador-diario.json.tmp"), "{ pela metade").unwrap();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("a pasta só tem o resto de um diário");
    assert_eq!(c.texto("axiordos-arq.exe"), "EXE v1");
    sem_restos(&c);
}

#[test]
fn diario_temporario_depois_de_uma_morte_sai_na_recuperacao() {
    let c = instalado_pronto();
    let antes = Foto::de(&c);
    let e = c.atualizar(&pacote_v2(), morte_depois_de(5)).unwrap_err();
    assert_eq!(e.codigo, Codigo::MorteSimulada);
    fs::write(c.pasta.join(format!("{NOME_DIARIO}.tmp")), "{ pela metade").unwrap();
    assert!(recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap());
    assert_eq!(Foto::de(&c), antes, "o temporário também sai");
}
