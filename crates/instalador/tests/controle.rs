//! Controle do motor na revisão do PR 1 (itens B3, I1, I2, I3 e I5): diário e registro
//! validados antes de qualquer passo, pasta relativa, duas instalações no mesmo escopo, trava
//! contra duas operações na mesma pasta e associação que volta inteira. Cada teste descreve o
//! comportamento correto.

#[path = "comum/mod.rs"]
mod comum;

use std::fs;
use std::path::{Path, PathBuf};

use comum::{Cenario, Foto, pacote_v1, pacote_v2};
use instalador::Codigo;
use instalador::diario::{Diario, FORMATO_DIARIO, NOME_DIARIO, NOME_TRAVA, Passo};
use instalador::instalacao::Instalacao;
use instalador::local::Escopo;
use instalador::pacote::{NOME_PROGRAMA, Pacote};
use instalador::sistema::{RegistroPrograma, Sistema};
use instalador::transacao::{self, Injecao, PedidoAtualizar, PedidoInstalar, recuperar_com};

/// Grava o diário como veio (sem passar pela gravação do motor, para testar o que a leitura aceita).
fn gravar_diario_cru(pasta: &Path, d: &Diario) {
    fs::write(pasta.join(NOME_DIARIO), serde_json::to_vec(d).unwrap()).unwrap();
}

/// Um diário de `operacao` na pasta, com os passos dados.
fn diario_com(operacao: &str, pasta: &Path, passos: Vec<Passo>) -> Diario {
    let mut d = Diario::novo(operacao, pasta);
    d.passos = passos;
    d
}

/// B3 (sonda s2): um arquivo listado como atalho no `instalacao.json`, fora das pastas de atalho,
/// não é apagado na desinstalação. O motor ignora a entrada e avisa.
#[test]
fn desinstalar_nao_apaga_arquivo_listado_como_atalho_fora_das_pastas() {
    let c = Cenario::instalado();
    let projeto = c.usuario.join("Documentos").join("obra.axarq");
    fs::create_dir_all(projeto.parent().unwrap()).unwrap();
    fs::write(&projeto, "obra do usuário").unwrap();
    let mut registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    registro.atalhos.push(projeto.clone());
    fs::write(c.pasta.join("instalacao.json"), registro.para_bytes()).unwrap();

    let r = c
        .desinstalar(false, Injecao::default())
        .expect("desinstala");

    assert_eq!(fs::read_to_string(&projeto).unwrap(), "obra do usuário");
    assert!(
        r.avisos.iter().any(|a| a.contains("não é do programa")),
        "avisos: {:?}",
        r.avisos
    );
}

/// B3 (sonda s5): um diário com `Criar` fora da pasta é recusado antes de qualquer passo. O
/// arquivo do usuário fica, e o diário também.
#[test]
fn diario_com_arquivo_fora_da_pasta_e_recusado_e_nada_e_tocado() {
    let c = Cenario::instalado();
    let projeto = c.usuario.join("obra.axarq");
    fs::create_dir_all(&c.usuario).unwrap();
    fs::write(&projeto, "obra").unwrap();
    let d = diario_com(
        "atualizar",
        &c.pasta,
        vec![Passo::Criar {
            caminho: projeto.clone(),
        }],
    );
    gravar_diario_cru(&c.pasta, &d);
    let antes = Foto::de(&c);

    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();

    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert_eq!(Foto::de(&c), antes, "a recusa não pode mexer em nada");
    assert!(projeto.exists());
}

/// B3: um diário de outra pasta, ou de um formato que não é o nosso, é recusado.
#[test]
fn diario_de_outra_pasta_ou_de_outro_formato_e_recusado() {
    let c = Cenario::instalado();
    let outra = c.raiz.path().join("outra");
    fs::create_dir_all(&outra).unwrap();
    let d = diario_com(
        "atualizar",
        &outra,
        vec![Passo::Criar {
            caminho: c.caminho("ajuda/leia.txt"),
        }],
    );
    gravar_diario_cru(&c.pasta, &d);
    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();
    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert!(
        c.existe("ajuda/leia.txt"),
        "diário de outra pasta: nada apagado"
    );

    let mut d2 = diario_com("atualizar", &c.pasta, Vec::new());
    d2.formato = FORMATO_DIARIO + 1;
    gravar_diario_cru(&c.pasta, &d2);
    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();
    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert!(
        c.existe("ajuda/leia.txt"),
        "formato desconhecido: nada apagado"
    );
}

/// B3: um atalho no diário só vale se for um dos atalhos conhecidos do programa.
#[test]
fn diario_com_atalho_fora_das_pastas_de_atalho_e_recusado() {
    let c = Cenario::instalado();
    let estranho = c.usuario.join("Desktop").join("Outro.lnk");
    fs::create_dir_all(estranho.parent().unwrap()).unwrap();
    fs::write(&estranho, "do usuário").unwrap();
    let d = diario_com(
        "atualizar",
        &c.pasta,
        vec![Passo::Atalho {
            caminho: estranho.clone(),
        }],
    );
    gravar_diario_cru(&c.pasta, &d);

    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();

    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert!(estranho.exists());
}

/// B3: uma pasta sem `instalacao.json` só se recupera por diário de instalar ou de desinstalar. Um
/// diário de atualizar nela é recusado e o arquivo do usuário fica.
#[test]
fn pasta_sem_registro_nao_e_recuperada_por_diario_de_atualizar() {
    let c = Cenario::novo();
    fs::create_dir_all(&c.pasta).unwrap();
    let meu = c.pasta.join("meu.txt");
    fs::write(&meu, "dele").unwrap();
    let d = diario_com(
        "atualizar",
        &c.pasta,
        vec![Passo::Criar {
            caminho: meu.clone(),
        }],
    );
    gravar_diario_cru(&c.pasta, &d);

    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();

    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert_eq!(fs::read_to_string(&meu).unwrap(), "dele");
}

/// I1 (sonda s6): o pedido com pasta relativa grava a pasta absoluta no diário. Uma recuperação
/// feita de outro diretório, com a pasta absoluta, desfaz a atualização interrompida.
/// Muda o diretório atual do processo; os outros testes usam caminhos absolutos.
#[test]
fn pasta_relativa_e_gravada_absoluta_e_a_recuperacao_de_outro_diretorio_desfaz() {
    let c = Cenario::instalado();
    let antes = Foto::de(&c);
    let pai = c.pasta.parent().unwrap().to_path_buf();
    let cwd_original = std::env::current_dir().unwrap();
    std::env::set_current_dir(&pai).unwrap();
    let mut pac = Pacote::abrir(pacote_v2()).unwrap();
    let pedido = PedidoAtualizar {
        pasta: PathBuf::from("Arq"),
        todos_componentes: true,
        adicionar_componentes: Vec::new(),
        remover_componentes: Vec::new(),
    };
    let morte = Injecao {
        morrer_no_passo: Some(10),
        ..Default::default()
    };
    let parou = c.rodar(morte, None, &mut |_| {}, |ctx| {
        transacao::atualizar(ctx, &pedido, &mut pac, &c.copia)
    });
    std::env::set_current_dir(c.raiz.path()).unwrap();
    let recuperou = recuperar_com(&c.pasta, &c.sistema, &c.ambiente);
    std::env::set_current_dir(cwd_original).unwrap();

    assert!(
        parou.is_err(),
        "a morte simulada devia interromper a atualização"
    );
    assert!(recuperou.unwrap(), "a recuperação achou o diário");
    assert_eq!(Foto::de(&c), antes, "a versão antiga voltou inteira");
}

/// I2 (sonda s4): uma segunda instalação no mesmo escopo, em outra pasta, é recusada enquanto a
/// primeira existe. Nada é criado e a entrada do Windows fica como estava.
#[test]
fn segunda_instalacao_no_mesmo_escopo_e_recusada_sem_tocar_em_nada() {
    let c = Cenario::instalado();
    let antes = Foto::de(&c);
    let outra = c.raiz.path().join("outra").join("Arq");
    let mut pac = Pacote::abrir(pacote_v1()).unwrap();
    let pedido = PedidoInstalar {
        pasta: outra.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: true,
        componentes_opcionais: Vec::new(),
        atalho_area: false,
        associar: true,
    };

    let e = c
        .rodar(Injecao::default(), None, &mut |_| {}, |ctx| {
            transacao::instalar(ctx, &pedido, &mut pac, &c.copia)
        })
        .unwrap_err();

    assert_eq!(e.codigo, Codigo::Versao);
    assert!(
        e.mensagem.contains("Use Atualizar ou Desinstalar"),
        "{}",
        e.mensagem
    );
    assert!(!outra.exists());
    assert_eq!(Foto::de(&c), antes);
}

/// I2: desinstalar só apaga a entrada do Windows se ela aponta para a pasta desinstalada. Entrada
/// de outra pasta fica.
#[test]
fn desinstalar_nao_apaga_entrada_de_outra_pasta() {
    let c = Cenario::instalado();
    let outra = c.raiz.path().join("outra").join("Arq");
    c.sistema
        .registro_gravar(
            Escopo::SoParaMim,
            &RegistroPrograma::para(&outra, "0.9.0", 1),
        )
        .unwrap();

    c.desinstalar(false, Injecao::default())
        .expect("desinstala");

    let entrada = c
        .sistema
        .registro_ler(Escopo::SoParaMim)
        .unwrap()
        .expect("a entrada de outra pasta fica");
    assert_eq!(entrada.pasta, outra.display().to_string());
}

/// I3: se a instalação falha em qualquer passo, a associação de `.axarq` volta exatamente ao
/// ProgID anterior (com o comando que abria o programa de antes), e não ao programa novo.
#[test]
fn associacao_volta_inteira_quando_a_instalacao_falha_em_qualquer_passo() {
    let c = Cenario::novo();
    let outro = c.raiz.path().join("outro").join(NOME_PROGRAMA);
    c.sistema
        .associacao_gravar(Escopo::SoParaMim, &outro)
        .unwrap();
    let antes = Foto::de(&c);

    let mut passo = 1;
    loop {
        let injecao = Injecao {
            falhar_no_passo: Some(passo),
            ..Default::default()
        };
        match c.instalar(&pacote_v1(), injecao) {
            Ok(_) => break,
            Err(e) => {
                assert_eq!(e.codigo, Codigo::FalhaInjetada, "passo {passo}: {e}");
                assert_eq!(
                    Foto::de(&c),
                    antes,
                    "passo {passo}: a associação não voltou inteira"
                );
            }
        }
        passo += 1;
        assert!(passo < 400, "a instalação não terminou");
    }
    assert!(passo > 5, "poucos passos ({passo}), algo está errado");
}

/// Abre o arquivo da trava como faria outra operação.
fn abrir_trava(c: &Cenario) -> fs::File {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(c.pasta.join(NOME_TRAVA))
        .unwrap()
}

/// Uma morte injetada no passo `n` (a trava fica no disco, sem bloqueio).
fn morte_no_passo(n: usize) -> Injecao {
    Injecao {
        morrer_no_passo: Some(n),
        ..Default::default()
    }
}

/// B1 / I5: com outra operação viva na pasta (ela segura o bloqueio), a atualização para sem tocar
/// em nada.
#[test]
fn trava_de_outra_operacao_para_a_atualizacao_sem_tocar_em_nada() {
    let c = Cenario::instalado();
    let outra = abrir_trava(&c);
    outra.try_lock().expect("a outra operação pega o bloqueio");
    let antes = Foto::de(&c);

    let e = c.atualizar(&pacote_v2(), Injecao::default()).unwrap_err();

    assert_eq!(e.codigo, Codigo::PastaOcupada);
    assert!(e.mensagem.contains("em andamento"), "{}", e.mensagem);
    assert_eq!(Foto::de(&c), antes);
    assert!(
        c.pasta.join(NOME_TRAVA).exists(),
        "a trava da outra operação continua"
    );
    drop(outra);
}

/// B1: a morte de verdade deixa a trava no disco, sem bloqueio. Ela não impede a recuperação nem a
/// operação seguinte, e a recuperação tira a trava.
#[test]
fn trava_orfa_nao_impede_a_recuperacao_nem_a_proxima_operacao() {
    let c = Cenario::instalado();
    let antes = Foto::de(&c);

    let e = c.atualizar(&pacote_v2(), morte_no_passo(7)).unwrap_err();

    assert_eq!(e.codigo, Codigo::MorteSimulada);
    assert!(
        c.pasta.join(NOME_TRAVA).exists(),
        "a morte deixa a trava no disco"
    );
    assert!(
        recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap(),
        "achou o diário"
    );
    assert_eq!(Foto::de(&c), antes, "a versão antiga voltou inteira");
    assert!(
        !c.pasta.join(NOME_TRAVA).exists(),
        "a recuperação tirou a trava"
    );
    c.atualizar(&pacote_v2(), Injecao::default())
        .expect("a atualização seguinte roda");
}

/// B1: a recuperação toma a trava. Com uma operação viva na pasta, ela recusa e não toca no diário.
#[test]
fn recuperacao_com_operacao_viva_na_pasta_recusa_sem_tocar_em_nada() {
    let c = Cenario::instalado();
    let _ = c.atualizar(&pacote_v2(), morte_no_passo(7));
    let viva = abrir_trava(&c);
    viva.try_lock().expect("a outra operação pega o bloqueio");
    let antes = Foto::de(&c);

    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();

    assert_eq!(e.codigo, Codigo::PastaOcupada);
    assert_eq!(Foto::de(&c), antes, "nada foi tocado");
    assert!(c.pasta.join(NOME_DIARIO).exists(), "o diário continua");
    drop(viva);
}

/// I1 (sonda n4): um diário de instalar que lista um `.axarq` do usuário não apaga o projeto. A
/// recuperação recusa e a instalação não segue.
#[test]
fn diario_de_instalar_que_lista_um_axarq_do_usuario_nao_apaga_o_projeto() {
    let c = Cenario::novo();
    fs::create_dir_all(&c.pasta).unwrap();
    let obra = c.pasta.join("obra.axarq");
    fs::write(&obra, "obra do usuário").unwrap();
    let d = diario_com(
        "instalar",
        &c.pasta,
        vec![Passo::Criar {
            caminho: obra.clone(),
        }],
    );
    gravar_diario_cru(&c.pasta, &d);

    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();
    assert_eq!(e.codigo, Codigo::Recuperacao, "{}", e.mensagem);
    assert_eq!(fs::read_to_string(&obra).unwrap(), "obra do usuário");

    let r = c.instalar(&pacote_v1(), Injecao::default());
    assert!(r.is_err(), "a instalação não segue por cima do diário");
    assert_eq!(fs::read_to_string(&obra).unwrap(), "obra do usuário");
}

/// I1: um diário de instalar numa pasta sem registro não desfaz nada quando a pasta tem um arquivo
/// do usuário que o diário não lista.
#[test]
fn diario_de_instalar_com_arquivo_do_usuario_nao_listado_recusa_sem_tocar_em_nada() {
    let c = Cenario::novo();
    fs::create_dir_all(&c.pasta).unwrap();
    let do_usuario = c.pasta.join("meu-arquivo.txt");
    fs::write(&do_usuario, "meu").unwrap();
    let d = diario_com(
        "instalar",
        &c.pasta,
        vec![Passo::Criar {
            caminho: c.pasta.join("programa.exe"),
        }],
    );
    gravar_diario_cru(&c.pasta, &d);
    let antes = Foto::de(&c);

    let e = recuperar_com(&c.pasta, &c.sistema, &c.ambiente).unwrap_err();

    assert_eq!(e.codigo, Codigo::Recuperacao, "{}", e.mensagem);
    assert_eq!(Foto::de(&c), antes, "nada foi tocado");
    assert_eq!(fs::read_to_string(&do_usuario).unwrap(), "meu");
}

/// I5: a trava sai no fim de uma operação que falhou (e a pasta volta ao que era).
#[test]
fn trava_sai_no_fim_de_uma_operacao_com_falha() {
    let c = Cenario::instalado();
    let antes = Foto::de(&c);
    let injecao = Injecao {
        falhar_no_passo: Some(3),
        ..Default::default()
    };

    let e = c.atualizar(&pacote_v2(), injecao).unwrap_err();

    assert_eq!(e.codigo, Codigo::FalhaInjetada);
    assert!(!c.pasta.join(NOME_TRAVA).exists());
    assert_eq!(Foto::de(&c), antes);
}

/// I5: a trava sai no fim de uma operação que deu certo.
#[test]
fn trava_sai_no_fim_de_uma_operacao_bem_sucedida() {
    let c = Cenario::instalado();
    c.atualizar(&pacote_v2(), Injecao::default())
        .expect("atualiza");
    assert!(!c.pasta.join(NOME_TRAVA).exists());
    assert!(c.atalho_menu().exists(), "o atalho do menu continua");
}
