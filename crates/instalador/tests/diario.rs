//! Os testes do diário (`diario`): gravar e ler, desfazer passo a passo (inclusive passos que não
//! chegaram a acontecer), recusar desfazer quando o estado não bate, e a recuperação de uma
//! operação já confirmada.

use std::fs;
use std::path::{Path, PathBuf};

use instalador::diario::{self, Diario, NOME_DIARIO, PASTA_ANTERIOR, Passo};
use instalador::erro::Codigo;
use instalador::local::{self, Ambiente, Escopo};
use instalador::sistema::{EstadoAssociacao, RegistroPrograma, Sistema, SistemaEmMemoria};
use instalador::transacao::recuperar_com;
use tempfile::TempDir;

fn pasta_de_teste() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let pasta = dir.path().join("programa");
    fs::create_dir_all(&pasta).unwrap();
    (dir, pasta)
}

fn arvore(pasta: &Path) -> Vec<(String, Option<String>)> {
    let mut saida = Vec::new();
    fn ir(dir: &Path, base: &Path, saida: &mut Vec<(String, Option<String>)>) {
        let mut caminhos: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        caminhos.sort();
        for p in caminhos {
            let rel = p
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if p.is_dir() {
                saida.push((rel, None));
                ir(&p, base, saida);
            } else {
                saida.push((rel, Some(fs::read_to_string(&p).unwrap())));
            }
        }
    }
    ir(pasta, pasta, &mut saida);
    saida
}

fn diario_com(pasta: &Path, passos: Vec<Passo>) -> Diario {
    let mut d = Diario::novo("instalar", pasta);
    d.passos = passos;
    d
}

fn registro() -> RegistroPrograma {
    RegistroPrograma::para(Path::new("/tmp/programa"), "0.1.0", 1)
}

#[test]
fn diario_ida_e_volta_pelo_disco_com_todos_os_tipos_de_passo() {
    let (_dir, pasta) = pasta_de_teste();
    // O diário tem um passo de "Todos os usuários", então o ambiente é o de um diário público: a
    // pasta fica dentro de %ProgramFiles% e o atalho é o público (ver `diario::conferir_diario`).
    let base = pasta.parent().unwrap().to_path_buf();
    let amb = Ambiente::de(&[
        ("ProgramFiles", base.to_str().unwrap()),
        ("ProgramData", base.join("programdata").to_str().unwrap()),
    ]);
    let atalho = local::atalhos(Escopo::TodosUsuarios, &amb).menu.unwrap();
    let d = diario_com(
        &pasta,
        vec![
            Passo::CriarPasta {
                caminho: pasta.join("sub"),
            },
            Passo::Criar {
                caminho: pasta.join("a.txt"),
            },
            Passo::Mover {
                de: pasta.join("b"),
                para: pasta.join("c"),
            },
            Passo::Registro {
                escopo: Escopo::SoParaMim,
                anterior: Some(registro()),
            },
            Passo::Registro {
                escopo: Escopo::TodosUsuarios,
                anterior: None,
            },
            Passo::Associacao {
                escopo: Escopo::SoParaMim,
                anterior: EstadoAssociacao {
                    extensao: Some("Outro.Programa".into()),
                    progid: None,
                },
            },
            Passo::Atalho { caminho: atalho },
        ],
    );
    diario::gravar(&d).unwrap();
    let lido = diario::ler(&pasta, &amb)
        .unwrap()
        .expect("o diário gravado");
    assert_eq!(lido, d);
    assert!(
        !pasta.join(format!("{NOME_DIARIO}.tmp")).exists(),
        "o temporário sai"
    );
}

#[test]
fn ler_diario_ilegivel_e_erro_e_nao_toca_em_nada() {
    let (_dir, pasta) = pasta_de_teste();
    fs::write(pasta.join(NOME_DIARIO), "{ quebrado").unwrap();
    let e = diario::ler(&pasta, &Ambiente::de(&[])).unwrap_err();
    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert_eq!(
        fs::read_to_string(pasta.join(NOME_DIARIO)).unwrap(),
        "{ quebrado"
    );
}

#[test]
fn desfazer_e_idempotente_para_passos_que_nao_chegaram_a_acontecer() {
    let (_dir, pasta) = pasta_de_teste();
    fs::write(pasta.join("existente.txt"), "fica").unwrap();
    let d = diario_com(
        &pasta,
        vec![
            Passo::CriarPasta {
                caminho: pasta.join("novo"),
            },
            Passo::Criar {
                caminho: pasta.join("novo/a.txt"),
            },
            Passo::Mover {
                de: pasta.join("nao-existe"),
                para: pasta.join("destino"),
            },
            Passo::Atalho {
                caminho: pasta.join("x.lnk"),
            },
        ],
    );
    let sistema = SistemaEmMemoria::default();
    let antes = arvore(&pasta);
    let primeira = diario::desfazer(&d, &sistema).unwrap();
    let segunda = diario::desfazer(&d, &sistema).unwrap();
    assert_eq!(primeira, segunda);
    assert_eq!(
        arvore(&pasta),
        antes,
        "nada que não existia pode ser apagado"
    );
}

#[test]
fn desfazer_recusa_quando_origem_e_destino_existem_juntos() {
    let (_dir, pasta) = pasta_de_teste();
    fs::write(pasta.join("de.txt"), "origem").unwrap();
    fs::write(pasta.join("para.txt"), "destino").unwrap();
    let d = diario_com(
        &pasta,
        vec![Passo::Mover {
            de: pasta.join("de.txt"),
            para: pasta.join("para.txt"),
        }],
    );
    let antes = arvore(&pasta);
    let e = diario::desfazer(&d, &SistemaEmMemoria::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert_eq!(arvore(&pasta), antes, "não mexe em nenhum dos dois");
}

#[test]
fn desfazer_nao_apaga_pasta_no_lugar_de_um_arquivo_criado() {
    let (_dir, pasta) = pasta_de_teste();
    fs::create_dir_all(pasta.join("a.txt")).unwrap();
    fs::write(pasta.join("a.txt/do-usuario.txt"), "dele").unwrap();
    let d = diario_com(
        &pasta,
        vec![Passo::Criar {
            caminho: pasta.join("a.txt"),
        }],
    );
    let antes = arvore(&pasta);
    let e = diario::desfazer(&d, &SistemaEmMemoria::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::Recuperacao);
    assert_eq!(arvore(&pasta), antes);
}

#[test]
fn desfazer_devolve_as_pastas_criadas_da_mais_funda_para_a_mais_rasa() {
    let (_dir, pasta) = pasta_de_teste();
    let d = diario_com(
        &pasta,
        vec![
            Passo::CriarPasta {
                caminho: pasta.join("um"),
            },
            Passo::CriarPasta {
                caminho: pasta.join("um/dois"),
            },
        ],
    );
    let pastas = diario::desfazer(&d, &SistemaEmMemoria::default()).unwrap();
    assert_eq!(pastas, vec![pasta.join("um/dois"), pasta.join("um")]);
}

#[test]
fn encerrar_so_remove_pastas_vazias_e_o_diario() {
    let (_dir, pasta) = pasta_de_teste();
    fs::create_dir_all(pasta.join("cheia")).unwrap();
    fs::write(pasta.join("cheia/do-usuario.txt"), "dele").unwrap();
    fs::create_dir_all(pasta.join("vazia")).unwrap();
    let d = diario_com(&pasta, vec![]);
    diario::gravar(&d).unwrap();

    diario::encerrar(&pasta, &[pasta.join("cheia"), pasta.join("vazia")]).unwrap();
    assert!(!pasta.join("vazia").exists());
    assert!(pasta.join("cheia/do-usuario.txt").exists());
    assert!(!pasta.join(NOME_DIARIO).exists());
}

#[test]
fn recuperacao_de_operacao_confirmada_so_limpa_as_copias() {
    // Confirmada: a operação deu certo, e a recuperação só apaga as cópias de segurança e o diário.
    let (_dir, pasta) = pasta_de_teste();
    fs::create_dir_all(pasta.join(PASTA_ANTERIOR)).unwrap();
    fs::write(
        pasta.join(PASTA_ANTERIOR).join("00001.bak"),
        "versão antiga",
    )
    .unwrap();
    fs::write(pasta.join("programa.exe"), "versão nova").unwrap();
    let mut d = diario_com(
        &pasta,
        vec![
            Passo::CriarPasta {
                caminho: pasta.join(PASTA_ANTERIOR),
            },
            // Como uma instalação real gravaria: o `programa.exe` novo foi criado pela operação.
            Passo::Criar {
                caminho: pasta.join("programa.exe"),
            },
            Passo::Mover {
                de: pasta.join("programa.exe.velho"),
                para: pasta.join(PASTA_ANTERIOR).join("00001.bak"),
            },
        ],
    );
    d.confirmada = true;
    diario::gravar(&d).unwrap();

    assert!(recuperar_com(&pasta, &SistemaEmMemoria::default(), &Ambiente::de(&[])).unwrap());
    assert_eq!(
        fs::read_to_string(pasta.join("programa.exe")).unwrap(),
        "versão nova"
    );
    assert!(!pasta.join(PASTA_ANTERIOR).exists());
    assert!(!pasta.join(NOME_DIARIO).exists());
}

#[test]
fn recuperacao_sem_diario_nao_faz_nada() {
    let (_dir, pasta) = pasta_de_teste();
    fs::write(pasta.join("usuario.txt"), "dele").unwrap();
    let antes = arvore(&pasta);
    assert!(!recuperar_com(&pasta, &SistemaEmMemoria::default(), &Ambiente::de(&[])).unwrap());
    assert_eq!(arvore(&pasta), antes);
}

#[test]
fn recuperacao_desfaz_o_registro_e_a_associacao_do_sistema() {
    let (_dir, pasta) = pasta_de_teste();
    let sistema = SistemaEmMemoria::default();
    sistema
        .registro_gravar(Escopo::SoParaMim, &registro())
        .unwrap();
    let d = diario_com(
        &pasta,
        vec![Passo::Registro {
            escopo: Escopo::SoParaMim,
            anterior: None,
        }],
    );
    diario::gravar(&d).unwrap();
    assert!(recuperar_com(&pasta, &sistema, &Ambiente::de(&[])).unwrap());
    assert!(sistema.registro_ler(Escopo::SoParaMim).unwrap().is_none());
}

#[test]
fn desfazer_nao_apaga_nem_move_projeto_axarq() {
    let (_dir, pasta) = pasta_de_teste();
    let obra = pasta.join("obra.AXARQ");
    fs::write(&obra, "obra").unwrap();
    let d = diario_com(
        &pasta,
        vec![Passo::Criar {
            caminho: obra.clone(),
        }],
    );
    let e = diario::desfazer(&d, &SistemaEmMemoria::default()).unwrap_err();
    assert_eq!(e.codigo, Codigo::ArquivoDoUsuario);
    assert_eq!(fs::read_to_string(&obra).unwrap(), "obra");
}
