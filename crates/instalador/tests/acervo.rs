//! Testes de integração do componente opcional `acervo` e do empacotamento/extração em streaming.
//!
//! Cobrem:
//! 1. Empacotamento em arquivo e instalação com `acervo` marcado (`<pasta>/acervo/` ao lado de
//!    `axiordos-arq.exe`, com manifesto, licenças e arquivos íntegros).
//! 2. Instalação com `acervo` desmarcado (instala normalmente sem `acervo/`).
//! 3. Atualização, reparo (arquivo apagado e arquivo alterado no acervo) e desinstalação com
//!    `acervo`, preservando arquivos do usuário.
//! 4. Empacotamento e extração em streaming de arquivo grande sintético (4 MiB, múltiplo de vários
//!    buffers de 256 KiB), comprovando integridade byte a byte e SHA-256.

mod comum;

use std::fs;
use std::path::Path;

use comum::{Cenario, sem_andamento};
use instalador::empacotar::{
    ARQUIVOS_DO_CYCLES_OBRIGATORIOS, LICENCAS_ACERVO_OBRIGATORIAS, NOME_AVISOS_DE_TERCEIROS,
    NOME_LICENCA_OPENSKP, NOME_LICENCA_SKETCHCRAFT, NOME_MANIFESTO_ACERVO, OrigemDeComponente,
    anexar_pacote_em_executavel, empacotar_em_arquivo,
};
use instalador::instalacao::Instalacao;
use instalador::local::Escopo;
use instalador::pacote::{
    COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_OBRIGATORIO, NOME_PROGRAMA, Pacote,
    TAMANHO_BUFFER, sha256_de_arquivo, sha256_hex,
};
use instalador::transacao::{
    self, Injecao, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar, PedidoReparar,
};
use tempfile::TempDir;

fn gravar(raiz: &Path, relativo: &str, conteudo: &[u8]) {
    let caminho = raiz.join(relativo);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(caminho, conteudo).unwrap();
}

/// Monta uma pasta sintética do programa (com `axiordos-arq.exe` e as licenças de terceiros dele).
fn criar_pasta_programa(dir: &Path, versao: &str) {
    gravar(dir, NOME_PROGRAMA, format!("EXE {versao}").as_bytes());
    gravar(
        dir,
        NOME_LICENCA_OPENSKP,
        b"MIT License - OpenSKP (teste sintetico)\n",
    );
    gravar(
        dir,
        NOME_LICENCA_SKETCHCRAFT,
        b"MIT License - SketchCraft (teste sintetico)\n",
    );
    gravar(
        dir,
        NOME_AVISOS_DE_TERCEIROS,
        b"Avisos de terceiros (teste sintetico)\n",
    );
}

/// Monta uma pasta sintética do acervo no formato do `baixar_pacote.py --zip` (conteúdo sem
/// prefixo `acervo/`, que o empacotador prefixa em `acervo/`).
fn criar_pasta_acervo(dir: &Path, versao_material: &str, extras: &[(&str, &[u8])]) {
    let manifesto = format!(
        r#"{{"formato":1,"versao":"acervo-teste-{versao_material}","itens":[{{"id":"carvalho","licenca":"CC0-1.0","fonte":"Poly Haven"}}]}}"#
    );
    gravar(
        dir,
        NOME_MANIFESTO_ACERVO.trim_start_matches("acervo/"),
        manifesto.as_bytes(),
    );
    for licenca in LICENCAS_ACERVO_OBRIGATORIAS {
        let rel = licenca.trim_start_matches("acervo/");
        gravar(dir, rel, format!("Texto integral de {rel}\n").as_bytes());
    }
    gravar(
        dir,
        "materiais/carvalho/albedo.jpg",
        format!("JPG-CARVALHO-{versao_material}").as_bytes(),
    );
    gravar(
        dir,
        "ceus/estudio/luz.hdr",
        format!("HDR-ESTUDIO-{versao_material}").as_bytes(),
    );
    gravar(
        dir,
        "objetos/cadeira/modelo.glb",
        format!("GLB-CADEIRA-{versao_material}").as_bytes(),
    );
    for (rel, bytes) in extras {
        gravar(dir, rel, bytes);
    }
}

fn criar_pasta_cycles(dir: &Path, versao: &str) {
    for relativo in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
        gravar(
            dir,
            relativo.trim_start_matches("cycles/"),
            format!("CYCLES {versao} {relativo}").as_bytes(),
        );
    }
}

fn empacotar_completo(
    tmp: &Path,
    versao: &str,
    extras_acervo: &[(&str, &[u8])],
    com_cycles: bool,
) -> std::path::PathBuf {
    let dir_prog = tmp.join(format!("prog-{versao}"));
    let dir_acervo = tmp.join(format!("acervo-{versao}"));
    criar_pasta_programa(&dir_prog, versao);
    criar_pasta_acervo(&dir_acervo, versao, extras_acervo);

    let mut origens = vec![
        OrigemDeComponente {
            id: COMPONENTE_OBRIGATORIO.to_string(),
            obrigatorio: true,
            pasta: dir_prog,
        },
        OrigemDeComponente {
            id: COMPONENTE_ACERVO.to_string(),
            obrigatorio: false,
            pasta: dir_acervo,
        },
    ];
    let dir_cycles = tmp.join(format!("cycles-{versao}"));
    if com_cycles {
        criar_pasta_cycles(&dir_cycles, versao);
        origens.push(OrigemDeComponente {
            id: COMPONENTE_CYCLES.to_string(),
            obrigatorio: false,
            pasta: dir_cycles,
        });
    }
    let saida = tmp.join(format!("pacote-{versao}.zip"));
    empacotar_em_arquivo(versao, &origens, &saida).expect("empacotar_em_arquivo");
    saida
}

#[test]
fn instalar_com_acervo_habilitado_coloca_acervo_ao_lado_do_executavel() {
    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(tmp.path(), "1.0.0", &[], true);
    let mut pacote = Pacote::abrir_arquivo(&zip).expect("abrir pacote em streaming");

    let c = Cenario::novo();
    let pedido = PedidoInstalar {
        pasta: c.pasta.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: vec![COMPONENTE_ACERVO.to_string()],
        atalho_area: true,
        associar: true,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido, &mut pacote, &c.copia)
    })
    .expect("instalação com acervo");

    // Executável e pasta acervo/ lado a lado na raiz de instalação.
    assert!(c.existe(NOME_PROGRAMA));
    assert!(c.existe(NOME_MANIFESTO_ACERVO));
    for licenca in LICENCAS_ACERVO_OBRIGATORIAS {
        assert!(c.existe(licenca), "faltou licença {licenca}");
    }
    assert_eq!(
        c.texto("acervo/materiais/carvalho/albedo.jpg"),
        "JPG-CARVALHO-1.0.0"
    );
    assert_eq!(c.texto("acervo/ceus/estudio/luz.hdr"), "HDR-ESTUDIO-1.0.0");
    assert_eq!(
        c.texto("acervo/objetos/cadeira/modelo.glb"),
        "GLB-CADEIRA-1.0.0"
    );
    // Cycles não foi marcado, portanto não foi instalado.
    assert!(!c.existe("cycles/motor.dll"));

    let instalacao = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert!(
        instalacao
            .componentes
            .contains(&COMPONENTE_OBRIGATORIO.to_string())
    );
    assert!(
        instalacao
            .componentes
            .contains(&COMPONENTE_ACERVO.to_string())
    );
    assert!(
        !instalacao
            .componentes
            .contains(&COMPONENTE_CYCLES.to_string())
    );
}

#[test]
fn instalar_com_acervo_desmarcado_nao_cria_pasta_acervo() {
    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(tmp.path(), "1.0.0", &[], true);
    let mut pacote = Pacote::abrir_arquivo(&zip).expect("abrir pacote em streaming");

    let c = Cenario::novo();
    let pedido = PedidoInstalar {
        pasta: c.pasta.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: Vec::new(),
        atalho_area: false,
        associar: true,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido, &mut pacote, &c.copia)
    })
    .expect("instalação sem acervo");

    assert!(c.existe(NOME_PROGRAMA));
    assert!(!c.existe("acervo"));
    assert!(!c.existe(NOME_MANIFESTO_ACERVO));
    assert!(!c.existe("cycles/motor.dll"));

    let instalacao = Instalacao::ler(&c.pasta).unwrap().expect("instalacao.json");
    assert_eq!(
        instalacao.componentes,
        vec![COMPONENTE_OBRIGATORIO.to_string()]
    );
}

#[test]
fn atualizar_reparar_e_desinstalar_com_acervo() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(
        tmp.path(),
        "1.0.0",
        &[("materiais/antigo/albedo.jpg", b"ANTIGO-V1")],
        false,
    );
    let zip_v2 = empacotar_completo(
        tmp.path(),
        "1.1.0",
        &[("materiais/novo/albedo.jpg", b"NOVO-V2")],
        false,
    );

    let c = Cenario::novo();
    // 1. Instalar v1 com acervo.
    let mut pac_v1 = Pacote::abrir_arquivo(&zip_v1).unwrap();
    let pedido_instalar = PedidoInstalar {
        pasta: c.pasta.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: vec![COMPONENTE_ACERVO.to_string()],
        atalho_area: true,
        associar: true,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido_instalar, &mut pac_v1, &c.copia)
    })
    .expect("instalar v1");
    c.colocar_arquivos_do_usuario();
    assert!(c.existe("acervo/materiais/antigo/albedo.jpg"));

    // 2. Atualizar v1 -> v2 mantendo o componente acervo já instalado.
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

    assert_eq!(c.texto(NOME_PROGRAMA), "EXE 1.1.0");
    assert_eq!(
        c.texto("acervo/materiais/carvalho/albedo.jpg"),
        "JPG-CARVALHO-1.1.0"
    );
    assert_eq!(c.texto("acervo/materiais/novo/albedo.jpg"), "NOVO-V2");
    assert!(!c.existe("acervo/materiais/antigo/albedo.jpg"));
    c.conferir_arquivos_do_usuario();

    // 3. Danificar o acervo (apagar um arquivo e corromper outro) e reparar.
    fs::remove_file(c.caminho("acervo/ceus/estudio/luz.hdr")).unwrap();
    fs::write(
        c.caminho("acervo/materiais/carvalho/albedo.jpg"),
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
    .expect("reparar acervo");

    assert_eq!(c.texto("acervo/ceus/estudio/luz.hdr"), "HDR-ESTUDIO-1.1.0");
    assert_eq!(
        c.texto("acervo/materiais/carvalho/albedo.jpg"),
        "JPG-CARVALHO-1.1.0"
    );
    c.conferir_arquivos_do_usuario();

    // 4. Desinstalar remove o acervo inteiro e preserva os arquivos do usuário.
    let pedido_desinstalar = PedidoDesinstalar {
        pasta: c.pasta.clone(),
        apagar_config: false,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::desinstalar(ctx, &pedido_desinstalar)
    })
    .expect("desinstalar com acervo");

    assert!(!c.existe(NOME_PROGRAMA));
    assert!(!c.existe("acervo"));
    c.conferir_arquivos_do_usuario();
}

#[test]
fn empacotamento_e_extracao_em_streaming_de_arquivo_grande_sintetico() {
    // 4 MiB = 16 blocos de 256 KiB (TAMANHO_BUFFER), com dados pseudoaleatórios determinísticos
    // para atravessar dezenas de leituras/escritas em partes sem compressão trivial.
    let tamanho = TAMANHO_BUFFER * 16 + 13_579;
    let mut grande = vec![0u8; tamanho];
    let mut estado: u64 = 0x5EED_AC70_1234_5678;
    for byte in &mut grande {
        estado = estado
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *byte = (estado >> 33) as u8;
    }
    let hash_esperado = sha256_hex(&grande);

    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(
        tmp.path(),
        "2.0.0",
        &[
            // .jpg usa Stored (sem recompressão) e .glb usa Deflated — testa ambos em streaming.
            ("materiais/pedra_grande/albedo.jpg", &grande),
            (
                "objetos/grande/malha.glb",
                &grande[..TAMANHO_BUFFER * 5 + 321],
            ),
        ],
        false,
    );

    let mut pacote = Pacote::abrir_arquivo(&zip).expect("abrir pacote grande em streaming");
    let c = Cenario::novo();
    let pedido = PedidoInstalar {
        pasta: c.pasta.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: vec![COMPONENTE_ACERVO.to_string()],
        atalho_area: false,
        associar: false,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido, &mut pacote, &c.copia)
    })
    .expect("instalar arquivo grande em streaming");

    let destino_jpg = c.caminho("acervo/materiais/pedra_grande/albedo.jpg");
    let (tam_extraido, hash_extraido) = sha256_de_arquivo(&destino_jpg).unwrap();
    assert_eq!(tam_extraido, grande.len() as u64);
    assert_eq!(hash_extraido, hash_esperado);
    assert_eq!(fs::read(&destino_jpg).unwrap(), grande);

    let destino_glb = c.caminho("acervo/objetos/grande/malha.glb");
    let glb_esperado = &grande[..TAMANHO_BUFFER * 5 + 321];
    assert_eq!(fs::read(&destino_glb).unwrap(), glb_esperado);
}

#[test]
fn executavel_com_overlay_zip_anexado_em_streaming_extrai_com_integridade_byte_a_byte() {
    // Arquivo sintético maior que vários buffers de 256 KiB para validar streaming ponta a ponta.
    let tamanho = TAMANHO_BUFFER * 6 + 7_919;
    let mut payload = vec![0u8; tamanho];
    let mut estado: u64 = 0xCAFE_BABE_AC70_0001;
    for byte in &mut payload {
        estado = estado
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *byte = (estado >> 33) as u8;
    }
    let hash_esperado = sha256_hex(&payload);

    let tmp = TempDir::new().unwrap();
    let zip = empacotar_completo(
        tmp.path(),
        "2.1.0",
        &[("materiais/marmore/albedo.jpg", &payload)],
        false,
    );

    // Simula executável PE base (assinatura MZ + corpo binário > 1 buffer de 256 KiB).
    let mut prefixo_exe = vec![0u8; TAMANHO_BUFFER + 12_345];
    prefixo_exe[0..4].copy_from_slice(b"MZ\x90\x00");
    for (i, b) in prefixo_exe[4..].iter_mut().enumerate() {
        *b = ((i.wrapping_mul(17).wrapping_add(53)) & 0xff) as u8;
    }
    let base_exe = tmp.path().join("axiordos-arq-instalador-base.exe");
    fs::write(&base_exe, &prefixo_exe).unwrap();

    let instalador_unico = tmp.path().join("axiordos-arq-instalador.exe");
    anexar_pacote_em_executavel(&base_exe, &zip, &instalador_unico)
        .expect("anexar pacote ZIP ao executável base");

    // Abre o executável composto via Pacote::abrir_arquivo e instala normalmente.
    let mut pacote = Pacote::abrir_arquivo(&instalador_unico).expect("abrir overlay ZIP");
    let c = Cenario::novo();
    let pedido = PedidoInstalar {
        pasta: c.pasta.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: vec![COMPONENTE_ACERVO.to_string()],
        atalho_area: false,
        associar: false,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido, &mut pacote, &c.copia)
    })
    .expect("instalar a partir do executável com overlay ZIP");

    let destino = c.caminho("acervo/materiais/marmore/albedo.jpg");
    let (tam_extraido, hash_extraido) = sha256_de_arquivo(&destino).unwrap();
    assert_eq!(tam_extraido, payload.len() as u64);
    assert_eq!(hash_extraido, hash_esperado);
    assert_eq!(fs::read(&destino).unwrap(), payload);
    assert_eq!(c.texto(NOME_PROGRAMA), "EXE 2.1.0");
}

#[test]
fn atualizar_com_acervo_e_sem_acervo_adiciona_e_remove_so_o_acervo_sem_puxar_cycles() {
    let tmp = TempDir::new().unwrap();
    let zip_v1 = empacotar_completo(tmp.path(), "1.0.0", &[], true);
    let zip_v2 = empacotar_completo(tmp.path(), "1.1.0", &[], true);
    let zip_v3 = empacotar_completo(tmp.path(), "1.2.0", &[], true);

    let c = Cenario::novo();
    // 1. Instala v1 sem acervo e sem cycles (simulando --sem-acervo).
    let mut pac_v1 = Pacote::abrir_arquivo(&zip_v1).unwrap();
    let pedido_instalar = PedidoInstalar {
        pasta: c.pasta.clone(),
        escopo: Escopo::SoParaMim,
        todos_componentes: false,
        componentes_opcionais: Vec::new(),
        atalho_area: false,
        associar: true,
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::instalar(ctx, &pedido_instalar, &mut pac_v1, &c.copia)
    })
    .expect("instalar v1 sem acervo");
    c.colocar_arquivos_do_usuario();
    assert!(!c.existe("acervo"));
    assert!(!c.existe("cycles/motor.dll"));

    // 2. Atualiza para v2 com --com-acervo: adiciona apenas o acervo, sem puxar cycles.
    let mut pac_v2 = Pacote::abrir_arquivo(&zip_v2).unwrap();
    let pedido_add = PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: vec![COMPONENTE_ACERVO.to_string()],
        remover_componentes: Vec::new(),
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &pedido_add, &mut pac_v2, &c.copia)
    })
    .expect("atualizar v2 com acervo");

    assert_eq!(c.texto(NOME_PROGRAMA), "EXE 1.1.0");
    assert_eq!(
        c.texto("acervo/materiais/carvalho/albedo.jpg"),
        "JPG-CARVALHO-1.1.0"
    );
    assert!(!c.existe("cycles/motor.dll"));
    let reg_v2 = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert!(reg_v2.componentes.contains(&COMPONENTE_ACERVO.to_string()));
    assert!(!reg_v2.componentes.contains(&COMPONENTE_CYCLES.to_string()));
    c.conferir_arquivos_do_usuario();

    // 3. Atualiza para v3 com --sem-acervo: remove o acervo preservando arquivos do usuário.
    let mut pac_v3 = Pacote::abrir_arquivo(&zip_v3).unwrap();
    let pedido_rem = PedidoAtualizar {
        pasta: c.pasta.clone(),
        todos_componentes: false,
        adicionar_componentes: Vec::new(),
        remover_componentes: vec![COMPONENTE_ACERVO.to_string()],
    };
    c.rodar(Injecao::default(), None, &mut sem_andamento(), |ctx| {
        transacao::atualizar(ctx, &pedido_rem, &mut pac_v3, &c.copia)
    })
    .expect("atualizar v3 sem acervo");

    assert_eq!(c.texto(NOME_PROGRAMA), "EXE 1.2.0");
    assert!(!c.existe("acervo"));
    assert!(!c.existe("cycles/motor.dll"));
    let reg_v3 = Instalacao::ler(&c.pasta).unwrap().unwrap();
    assert!(!reg_v3.componentes.contains(&COMPONENTE_ACERVO.to_string()));
    assert_eq!(reg_v3.componentes, vec![COMPONENTE_OBRIGATORIO.to_string()]);
    c.conferir_arquivos_do_usuario();
}
