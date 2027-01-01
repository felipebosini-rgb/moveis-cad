//! Testes de integração dos pacotes de biblioteca `acervo-objetos` (marcado por padrão) e
//! `acervo-extra` (desmarcado por padrão), no molde dos testes do `acervo` (ver `tests/acervo.rs`).
//!
//! Cobrem:
//! 1. Instalação com objetos marcados (pasta `acervo-objetos/` ao lado do executável) e sem eles.
//! 2. Extra só entra quando pedido.
//! 3. Atualizar, reparar e desinstalar com os dois, preservando arquivos do usuário.
//! 4. Adicionar e remover só o que foi pedido na atualização.
//! 5. Pacote antigo, sem os componentes, continua instalando.

mod comum;

use std::fs;
use std::path::Path;

use comum::{Cenario, sem_andamento};
use instalador::empacotar::{
    ARQUIVOS_DO_CYCLES_OBRIGATORIOS, NOME_AVISOS_DE_TERCEIROS, NOME_LICENCA_OPENSKP,
    NOME_LICENCA_SKETCHCRAFT, OrigemDeComponente, empacotar_em_arquivo,
};
use instalador::instalacao::Instalacao;
use instalador::local::Escopo;
use instalador::pacote::{
    COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS, COMPONENTE_OBRIGATORIO, NOME_PROGRAMA,
    Pacote, sha256_hex,
};
use instalador::transacao::{
    self, Injecao, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar, PedidoReparar,
};
use tempfile::TempDir;

/// Teto de passos da atualização testados com falha: o laço para antes, quando a operação passa.
const MAX_PASSOS: usize = 400;

fn gravar(raiz: &Path, relativo: &str, conteudo: &[u8]) {
    let caminho = raiz.join(relativo);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(caminho, conteudo).unwrap();
}

/// Uma pasta do programa com `axiordos-arq.exe` e as três licenças de terceiros.
fn criar_pasta_programa(dir: &Path, versao: &str) {
    gravar(dir, NOME_PROGRAMA, format!("EXE {versao}").as_bytes());
    for nome in [
        NOME_LICENCA_OPENSKP,
        NOME_LICENCA_SKETCHCRAFT,
        NOME_AVISOS_DE_TERCEIROS,
    ] {
        gravar(dir, nome, b"MIT (teste sintetico)\n");
    }
}

/// Uma pasta de biblioteca no formato do `baixar_pacote.py`: `acervo.json` com os arquivos
/// listados (caminho, bytes e sha256), `release.json`, `LEIA-ME.md`, as licenças e os arquivos.
/// Monta a pasta de um pacote de biblioteca (`pacote` é `acervo-objetos` ou `acervo-extra`, que
/// vira o começo da versão do `acervo.json`).
fn criar_pasta_biblioteca(
    dir: &Path,
    pacote: &str,
    versao: &str,
    licencas: &[&str],
    prefixo: &str,
) {
    let arquivos = [
        (
            "objetos/cadeira.glb",
            format!("GLB-{prefixo}-{versao}").into_bytes(),
        ),
        (
            "objetos/cadeira-miniatura.jpg",
            format!("JPG-{prefixo}-{versao}").into_bytes(),
        ),
    ];
    let entradas: Vec<String> = arquivos
        .iter()
        .map(|(caminho, bytes)| {
            format!(
                r#"{{"caminho":"{caminho}","bytes":{},"sha256":"{}"}}"#,
                bytes.len(),
                sha256_hex(bytes)
            )
        })
        .collect();
    let manifesto = format!(
        r#"{{"formato":1,"versao":"{pacote}-{versao}","itens":[{{"id":"cadeira","arquivos":[{}]}}]}}"#,
        entradas.join(",")
    );
    gravar(dir, "acervo.json", manifesto.as_bytes());
    gravar(dir, "release.json", b"{}");
    gravar(dir, "LEIA-ME.md", b"Leia-me (teste sintetico)");
    for licenca in licencas {
        gravar(dir, &format!("LICENCAS/{licenca}"), b"LICENCA");
    }
    for (caminho, bytes) in &arquivos {
        gravar(dir, caminho, bytes);
    }
}

/// Uma pasta do motor da foto final (`cycles/`) com os cinco arquivos obrigatórios, na versão dada.
fn criar_pasta_cycles(dir: &Path, versao: &str) {
    for relativo in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
        gravar(
            dir,
            relativo.trim_start_matches("cycles/"),
            format!("CYCLES {versao} {relativo}").as_bytes(),
        );
    }
}

/// Empacota o programa e, se `com_cycles`, o motor da foto final, de uma versão.
fn empacotar_com_cycles(tmp: &Path, versao: &str, com_cycles: bool) -> std::path::PathBuf {
    let dir_prog = tmp.join(format!("prog-{versao}"));
    criar_pasta_programa(&dir_prog, versao);
    let mut origens = vec![OrigemDeComponente {
        id: COMPONENTE_OBRIGATORIO.to_string(),
        obrigatorio: true,
        pasta: dir_prog,
    }];
    if com_cycles {
        let dir_cycles = tmp.join(format!("cycles-{versao}"));
        criar_pasta_cycles(&dir_cycles, versao);
        origens.push(OrigemDeComponente {
            id: COMPONENTE_CYCLES.to_string(),
            obrigatorio: false,
            pasta: dir_cycles,
        });
    }
    let saida = tmp.join(format!("pacote-cycles-{versao}.zip"));
    empacotar_em_arquivo(versao, &origens, &saida).expect("empacotar_em_arquivo");
    saida
}

/// Empacota o programa e, se pedidos, os pacotes de biblioteca de uma versão. O conteúdo traz a
/// versão nos bytes, para conferir atualizações e reparos.
fn empacotar_completo(tmp: &Path, versao: &str, com_extra: bool) -> std::path::PathBuf {
    let dir_prog = tmp.join(format!("prog-{versao}"));
    criar_pasta_programa(&dir_prog, versao);
    let mut origens = vec![OrigemDeComponente {
        id: COMPONENTE_OBRIGATORIO.to_string(),
        obrigatorio: true,
        pasta: dir_prog,
    }];
    let dir_objetos = tmp.join(format!("objetos-{versao}"));
    criar_pasta_biblioteca(
        &dir_objetos,
        "acervo-objetos",
        versao,
        &["CC0-1.0.txt", "Apache-2.0.txt"],
        "OBJ",
    );
    origens.push(OrigemDeComponente {
        id: COMPONENTE_OBJETOS.to_string(),
        obrigatorio: false,
        pasta: dir_objetos,
    });
    if com_extra {
        let dir_extra = tmp.join(format!("extra-{versao}"));
        criar_pasta_biblioteca(
            &dir_extra,
            "acervo-extra",
            versao,
            &["CC-BY-4.0.txt"],
            "EXTRA",
        );
        origens.push(OrigemDeComponente {
            id: COMPONENTE_EXTRA.to_string(),
            obrigatorio: false,
            pasta: dir_extra,
        });
    }
    let saida = tmp.join(format!("pacote-{versao}.zip"));
    empacotar_em_arquivo(versao, &origens, &saida).expect("empacotar_em_arquivo");
    saida
}

fn pedido(pasta: &Path, opcionais: &[&str]) -> PedidoInstalar {
    PedidoInstalar {
        pasta: pasta.to_path_buf(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: opcionais.iter().map(|s| s.to_string()).collect(),
        atalho_area: false,
        associar: true,
    }
}

#[test]
fn instalar_com_objetos_marcados_coloca_a_pasta_ao_lado_do_executavel() {
    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(tmp.path(), "1.0.0", true);
    let mut pacote = Pacote::abrir_arquivo(&zip).unwrap();

    let c = Cenario::novo();
    let p = pedido(&c.pasta, &[COMPONENTE_OBJETOS]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pacote, &c.copia)
    })
    .expect("instalação com objetos");

    assert!(c.existe(NOME_PROGRAMA));
    assert_eq!(
        c.texto("acervo-objetos/objetos/cadeira.glb"),
        "GLB-OBJ-1.0.0"
    );
    assert!(c.existe("acervo-objetos/acervo.json"));
    assert!(c.existe("acervo-objetos/LICENCAS/CC0-1.0.txt"));
    // O extra não foi pedido, então não entrou.
    assert!(!c.existe("acervo-extra"));

    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(
        registro
            .componentes
            .contains(&COMPONENTE_OBJETOS.to_string())
    );
    assert!(!registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
}

#[test]
fn instalar_sem_objetos_nao_cria_a_pasta() {
    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(tmp.path(), "1.0.0", true);
    let mut pacote = Pacote::abrir_arquivo(&zip).unwrap();

    let c = Cenario::novo();
    let p = pedido(&c.pasta, &[]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pacote, &c.copia)
    })
    .expect("instalação sem objetos");

    assert!(c.existe(NOME_PROGRAMA));
    assert!(!c.existe("acervo-objetos"));
    assert!(!c.existe("acervo-extra"));
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert_eq!(
        registro.componentes,
        vec![COMPONENTE_OBRIGATORIO.to_string()]
    );
}

#[test]
fn extra_so_entra_quando_pedido() {
    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(tmp.path(), "1.0.0", true);
    let mut pacote = Pacote::abrir_arquivo(&zip).unwrap();

    let c = Cenario::novo();
    let p = pedido(&c.pasta, &[COMPONENTE_OBJETOS, COMPONENTE_EXTRA]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pacote, &c.copia)
    })
    .expect("instalação com extra");

    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.0.0"
    );
    assert!(c.existe("acervo-extra/LICENCAS/CC-BY-4.0.txt"));
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert!(registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
}

#[test]
fn atualizar_reparar_e_desinstalar_com_objetos_e_extra() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_v2 = empacotar_completo(tmp.path(), "1.1.0", true);

    let c = Cenario::novo();
    // 1. Instalar v1 com objetos e extra.
    let mut pac_v1 = Pacote::abrir_arquivo(&zip_v1).unwrap();
    let p = pedido(&c.pasta, &[COMPONENTE_OBJETOS, COMPONENTE_EXTRA]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pac_v1, &c.copia)
    })
    .expect("instalar v1");
    c.colocar_arquivos_do_usuario();

    // 2. Atualizar para v2 sem pedir nada: os componentes instalados ficam.
    let mut pac_v2 = Pacote::abrir_arquivo(&zip_v2).unwrap();
    let pedido_atualizar = PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: Vec::new(),
        remover_componentes: Vec::new(),
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &pedido_atualizar, &mut pac_v2, &c.copia)
    })
    .expect("atualizar v2");
    assert_eq!(
        c.texto("acervo-objetos/objetos/cadeira.glb"),
        "GLB-OBJ-1.1.0"
    );
    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.1.0"
    );
    c.conferir_arquivos_do_usuario();

    // 3. Danificar os dois pacotes e reparar.
    fs::remove_file(c.caminho("acervo-extra/objetos/cadeira.glb")).unwrap();
    fs::write(
        c.caminho("acervo-objetos/objetos/cadeira.glb"),
        b"corrompido",
    )
    .unwrap();
    let mut pac_reparo = Pacote::abrir_arquivo(&zip_v2).unwrap();
    let pedido_reparar = PedidoReparar {
        pasta: c.pasta.clone(),
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::reparar(ctx, &pedido_reparar, &mut pac_reparo, &c.copia)
    })
    .expect("reparar");
    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.1.0"
    );
    assert_eq!(
        c.texto("acervo-objetos/objetos/cadeira.glb"),
        "GLB-OBJ-1.1.0"
    );
    c.conferir_arquivos_do_usuario();

    // 4. Desinstalar leva os dois e preserva os arquivos do usuário.
    let pedido_desinstalar = PedidoDesinstalar {
        pasta: c.pasta.clone(),
        apagar_config: false,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::desinstalar(ctx, &pedido_desinstalar)
    })
    .expect("desinstalar");
    assert!(!c.existe(NOME_PROGRAMA));
    assert!(!c.existe("acervo-objetos"));
    assert!(!c.existe("acervo-extra"));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn atualizar_adiciona_o_extra_e_remove_os_objetos_so_do_que_foi_pedido() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_v2 = empacotar_completo(tmp.path(), "1.1.0", true);
    let zip_v3 = empacotar_completo(tmp.path(), "1.2.0", true);

    let c = Cenario::novo();
    // Instala v1 só com os objetos.
    let mut pac_v1 = Pacote::abrir_arquivo(&zip_v1).unwrap();
    let p = pedido(&c.pasta, &[COMPONENTE_OBJETOS]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pac_v1, &c.copia)
    })
    .expect("instalar v1");
    c.colocar_arquivos_do_usuario();
    assert!(!c.existe("acervo-extra"));

    // v2 com --com-extra: adiciona o extra e mantém os objetos.
    let mut pac_v2 = Pacote::abrir_arquivo(&zip_v2).unwrap();
    let pedido_add = PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: vec![COMPONENTE_EXTRA.to_string()],
        remover_componentes: Vec::new(),
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &pedido_add, &mut pac_v2, &c.copia)
    })
    .expect("atualizar com extra");
    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.1.0"
    );
    assert!(c.existe("acervo-objetos/acervo.json"));
    c.conferir_arquivos_do_usuario();

    // v3 com --sem-objetos: tira os objetos e mantém o extra.
    let mut pac_v3 = Pacote::abrir_arquivo(&zip_v3).unwrap();
    let pedido_rem = PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: Vec::new(),
        remover_componentes: vec![COMPONENTE_OBJETOS.to_string()],
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &pedido_rem, &mut pac_v3, &c.copia)
    })
    .expect("atualizar sem objetos");
    assert!(!c.existe("acervo-objetos"));
    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.2.0"
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert!(
        !registro
            .componentes
            .contains(&COMPONENTE_OBJETOS.to_string())
    );
    assert!(registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn pacote_antigo_sem_biblioteca_instala_mesmo_com_os_opcionais_pedidos() {
    // Pacote de antes da biblioteca: só o programa. Pedir objetos ou extra não quebra a instalação.
    let tmp = TempDir::new().unwrap();
    let dir_prog = tmp.path().join("prog-antigo");
    criar_pasta_programa(&dir_prog, "0.9.0");
    let saida = tmp.path().join("antigo.zip");
    empacotar_em_arquivo(
        "0.9.0",
        &[OrigemDeComponente {
            id: COMPONENTE_OBRIGATORIO.to_string(),
            obrigatorio: true,
            pasta: dir_prog,
        }],
        &saida,
    )
    .unwrap();
    let mut pacote = Pacote::abrir_arquivo(&saida).unwrap();

    let c = Cenario::novo();
    let p = pedido(&c.pasta, &[COMPONENTE_OBJETOS, COMPONENTE_EXTRA]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pacote, &c.copia)
    })
    .expect("pacote antigo instala");

    assert!(c.existe(NOME_PROGRAMA));
    assert!(!c.existe("acervo-objetos"));
    assert!(!c.existe("acervo-extra"));
    let registro = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert_eq!(
        registro.componentes,
        vec![COMPONENTE_OBRIGATORIO.to_string()]
    );
}

/// Todos os arquivos da pasta (caminho com `/` e conteúdo), para comparar antes e depois de uma
/// operação que falha.
fn foto(pasta: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn andar(raiz: &Path, atual: &Path, saida: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for entrada in fs::read_dir(atual).unwrap() {
            let caminho = entrada.unwrap().path();
            if caminho.is_dir() {
                andar(raiz, &caminho, saida);
            } else {
                let relativo = caminho
                    .strip_prefix(raiz)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                saida.insert(relativo, fs::read(&caminho).unwrap());
            }
        }
    }
    let mut saida = std::collections::BTreeMap::new();
    andar(pasta, pasta, &mut saida);
    saida
}

fn atualizacao(pasta: &Path) -> PedidoAtualizar {
    PedidoAtualizar {
        pasta: pasta.to_path_buf(),
        todos_componentes: false,
        adicionar_componentes: Vec::new(),
        remover_componentes: Vec::new(),
    }
}

/// Instala a 1.0.0 com objetos e extra, e põe os arquivos do usuário.
fn instalar_com_extra(c: &Cenario, zip: &Path) {
    let mut pacote = Pacote::abrir_arquivo(zip).unwrap();
    let p = pedido(&c.pasta, &[COMPONENTE_OBJETOS, COMPONENTE_EXTRA]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pacote, &c.copia)
    })
    .expect("instalar com o extra");
    c.colocar_arquivos_do_usuario();
}

#[test]
fn atualizar_sem_o_extra_guarda_o_extra_e_a_volta_com_ele() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_sem_extra = empacotar_completo(tmp.path(), "1.1.0", false);
    let zip_com_extra = empacotar_completo(tmp.path(), "1.2.0", true);

    let c = Cenario::novo();
    instalar_com_extra(&c, &zip_v1);

    // Atualizar para 1.1, que não traz o extra: ele fica no disco e no registro, com o que tinha.
    let mut sem_extra = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    let relatorio = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut sem_extra, &c.copia)
        })
        .expect("atualizar sem o extra");
    assert_eq!(
        c.texto("acervo-objetos/objetos/cadeira.glb"),
        "GLB-OBJ-1.1.0"
    );
    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.0.0"
    );
    assert!(
        relatorio
            .avisos
            .contains(&transacao::texto_de_componente_mantido(COMPONENTE_EXTRA).to_string()),
        "{:?}",
        relatorio.avisos
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
    assert!(
        registro
            .arquivos
            .iter()
            .any(|a| a.caminho == "acervo-extra/objetos/cadeira.glb")
    );
    c.conferir_arquivos_do_usuario();

    // Atualizar para 1.2, que traz o extra de novo: o que ficou guardado é trocado pelo pacote.
    let mut com_extra = Pacote::abrir_arquivo(&zip_com_extra).unwrap();
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut com_extra, &c.copia)
    })
    .expect("atualizar com o extra");
    assert_eq!(
        c.texto("acervo-extra/objetos/cadeira.glb"),
        "GLB-EXTRA-1.2.0"
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn atualizar_pedindo_para_tirar_o_extra_com_pacote_sem_ele_remove_e_nao_diz_que_continua() {
    // `--sem-extra` com um pacote que não traz o extra: o extra sai (não fica guardado) e o aviso
    // não diz que os modelos que a instalação já tem continuam.
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_sem_extra = empacotar_completo(tmp.path(), "1.1.0", false);

    let c = Cenario::novo();
    instalar_com_extra(&c, &zip_v1);

    let mut sem_extra = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    let pedido = PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: Vec::new(),
        remover_componentes: vec![COMPONENTE_EXTRA.to_string()],
    };
    let relatorio = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::atualizar(ctx, &pedido, &mut sem_extra, &c.copia)
        })
        .expect("atualizar tirando o extra");
    assert!(
        !c.existe("acervo-extra/objetos/cadeira.glb"),
        "o extra pedido para sair continuou no disco"
    );
    assert!(
        !relatorio
            .avisos
            .contains(&transacao::texto_de_componente_mantido(COMPONENTE_EXTRA).to_string()),
        "{:?}",
        relatorio.avisos
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(!registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
    assert!(
        !registro
            .arquivos
            .iter()
            .any(|a| a.caminho.starts_with("acervo-extra/"))
    );
    c.conferir_arquivos_do_usuario();
}

#[test]
fn desinstalar_depois_de_atualizar_sem_o_extra_leva_o_extra_guardado() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_sem_extra = empacotar_completo(tmp.path(), "1.1.0", false);

    let c = Cenario::novo();
    instalar_com_extra(&c, &zip_v1);
    let mut sem_extra = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut sem_extra, &c.copia)
    })
    .expect("atualizar sem o extra");
    assert!(c.existe("acervo-extra/objetos/cadeira.glb"));

    let pedido_desinstalar = PedidoDesinstalar {
        pasta: c.pasta.clone(),
        apagar_config: false,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::desinstalar(ctx, &pedido_desinstalar)
    })
    .expect("desinstalar");
    assert!(!c.existe(NOME_PROGRAMA));
    assert!(
        !c.existe("acervo-extra"),
        "o extra guardado tem de sair na desinstalação"
    );
    assert!(!c.existe("acervo-objetos"));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn reparar_com_pacote_sem_o_extra_mantem_o_extra_e_avisa() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_sem_extra = empacotar_completo(tmp.path(), "1.1.0", false);

    let c = Cenario::novo();
    instalar_com_extra(&c, &zip_v1);
    let mut sem_extra = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut sem_extra, &c.copia)
    })
    .expect("atualizar sem o extra");

    // Apaga um arquivo do extra guardado: o pacote não traz o extra, então não é reposto.
    fs::remove_file(c.caminho("acervo-extra/objetos/cadeira.glb")).unwrap();
    let mut pacote = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    let relatorio = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::reparar(
                ctx,
                &PedidoReparar {
                    pasta: c.pasta.clone(),
                },
                &mut pacote,
                &c.copia,
            )
        })
        .expect("reparar com pacote sem o extra");
    assert!(!c.existe("acervo-extra/objetos/cadeira.glb"));
    assert!(
        relatorio
            .avisos
            .iter()
            .any(|a| a.contains("acervo-extra/objetos/cadeira.glb")),
        "{:?}",
        relatorio.avisos
    );
    // A mensagem não pode dizer que está tudo íntegro: falta um arquivo do extra guardado.
    assert!(
        !relatorio.mensagem.contains("os arquivos estão íntegros"),
        "{}",
        relatorio.mensagem
    );
    assert!(
        relatorio
            .mensagem
            .contains("Deixei como está 1 arquivo(s) de componente que ele não traz"),
        "{}",
        relatorio.mensagem
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(registro.componentes.contains(&COMPONENTE_EXTRA.to_string()));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn reparar_repoe_o_do_pacote_e_diz_o_que_deixou_de_componente() {
    // Um arquivo do programa mudou (é reposto) e um do extra guardado sumiu (fica como está): a
    // mensagem diz as duas coisas.
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_sem_extra = empacotar_completo(tmp.path(), "1.1.0", false);

    let c = Cenario::novo();
    instalar_com_extra(&c, &zip_v1);
    let mut sem_extra = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut sem_extra, &c.copia)
    })
    .expect("atualizar sem o extra");

    fs::remove_file(c.caminho("acervo-extra/objetos/cadeira.glb")).unwrap();
    fs::write(c.caminho(NOME_PROGRAMA), b"mudado").unwrap();
    let mut pacote = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
    let relatorio = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::reparar(
                ctx,
                &PedidoReparar {
                    pasta: c.pasta.clone(),
                },
                &mut pacote,
                &c.copia,
            )
        })
        .expect("reparar");
    assert_eq!(relatorio.arquivos, 1, "{:?}", relatorio.avisos);
    assert_eq!(c.texto(NOME_PROGRAMA), "EXE 1.1.0");
    assert_eq!(
        relatorio.mensagem,
        "Reparado: 1 arquivo(s) recuperado(s). Deixei como está 1 arquivo(s) de componente que este instalador não traz."
    );
    assert!(!c.existe("acervo-extra/objetos/cadeira.glb"));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn falha_em_qualquer_passo_da_atualizacao_sem_o_extra_volta_com_tudo() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", true);
    let zip_sem_extra = empacotar_completo(tmp.path(), "1.1.0", false);

    // Para cada passo, uma instalação nova que falha ali: a pasta tem de voltar a ser a de antes.
    let mut passos_testados = 0;
    for passo in 1..=MAX_PASSOS {
        let c = Cenario::novo();
        instalar_com_extra(&c, &zip_v1);
        let antes = foto(&c.pasta);
        let mut sem_extra = Pacote::abrir_arquivo(&zip_sem_extra).unwrap();
        let resultado = c.rodar(
            Injecao {
                falhar_no_passo: Some(passo),
                ..Default::default()
            },
            None,
            &mut sem_andamento(),
            |ctx| transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut sem_extra, &c.copia),
        );
        if resultado.is_ok() {
            break;
        }
        passos_testados += 1;
        assert_eq!(
            foto(&c.pasta),
            antes,
            "a falha no passo {passo} deixou a pasta diferente da de antes"
        );
        c.conferir_arquivos_do_usuario();
    }
    assert!(
        passos_testados >= 3,
        "poucos passos testados: {passos_testados}"
    );
}

#[test]
fn reparar_com_pacote_sem_o_cycles_mantem_o_cycles_e_avisa() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_com_cycles(tmp.path(), "1.0.0", true);
    let zip_sem_cycles = empacotar_com_cycles(tmp.path(), "1.1.0", false);

    let c = Cenario::novo();
    let mut pacote_v1 = Pacote::abrir_arquivo(&zip_v1).unwrap();
    let p = pedido(&c.pasta, &[COMPONENTE_CYCLES]);
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &p, &mut pacote_v1, &c.copia)
    })
    .expect("instalar com o cycles");
    c.colocar_arquivos_do_usuario();
    let mut sem_cycles = Pacote::abrir_arquivo(&zip_sem_cycles).unwrap();
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &atualizacao(&c.pasta), &mut sem_cycles, &c.copia)
    })
    .expect("atualizar sem o cycles");
    assert!(c.existe("cycles/axiordos-render.exe"));

    // Apaga um arquivo do motor guardado: o pacote não traz o motor, então não é reposto.
    fs::remove_file(c.caminho("cycles/axiordos-render.exe")).unwrap();
    let mut pacote = Pacote::abrir_arquivo(&zip_sem_cycles).unwrap();
    let relatorio = c
        .rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
            transacao::reparar(
                ctx,
                &PedidoReparar {
                    pasta: c.pasta.clone(),
                },
                &mut pacote,
                &c.copia,
            )
        })
        .expect("reparar com pacote sem o cycles");
    assert!(!c.existe("cycles/axiordos-render.exe"));
    assert!(
        relatorio
            .avisos
            .iter()
            .any(|a| a.contains("cycles/axiordos-render.exe")),
        "{:?}",
        relatorio.avisos
    );
    assert!(
        !relatorio.mensagem.contains("os arquivos estão íntegros"),
        "{}",
        relatorio.mensagem
    );
    assert!(
        relatorio
            .mensagem
            .contains("Deixei como está 1 arquivo(s) de componente que ele não traz"),
        "{}",
        relatorio.mensagem
    );
    let registro = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(
        registro
            .componentes
            .contains(&COMPONENTE_CYCLES.to_string())
    );
    c.conferir_arquivos_do_usuario();
}
