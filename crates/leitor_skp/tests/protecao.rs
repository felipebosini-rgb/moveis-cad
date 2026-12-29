//! Proteções da leitura: panic vira erro, tempo esgotado e cancelamento largam o chamador e param a
//! thread, o limite de arquivo recusa antes de ler, os limites de saída recusam com erro claro, e os
//! erros de disco saem como erro (não panic).
//!
//! Os testes de leitor injetado (panic, lento) não dependem da OpenSKP; os de limite e de disco usam
//! um .skp gerado pelo escritor da OpenSKP.

mod comum;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use comum::{gerar_cadeia, gerar_chapa_texturizada, gerar_skp, opcoes_padrao};
use leitor_skp::interno_para_testes::{
    leitor_com_panic, leitor_com_panic_sem_texto, leitor_de_saida_lenta, leitor_lento,
    ler_bytes_com_leitor,
};
use leitor_skp::{Erro, Grandeza, Opcoes, ler_arquivo, ler_bytes, ler_como_cena};

#[test]
fn panic_vira_falha_interna_com_o_texto_do_panic() {
    let erro = ler_bytes_com_leitor(
        gerar_skp(),
        &opcoes_padrao(),
        leitor_com_panic("estouro de teste"),
    )
    .expect_err("o panic deveria virar erro");
    match &erro {
        Erro::FalhaInterna { detalhe } => {
            assert!(detalhe.contains("estouro de teste"), "{detalhe}");
        }
        outro => panic!("esperava FalhaInterna, veio {outro:?}"),
    }
    assert!(erro.to_string().contains("erro interno"), "{erro}");
    assert!(
        !erro.to_string().contains("estouro de teste"),
        "o texto técnico não vai para a tela"
    );
}

#[test]
fn panic_sem_texto_tambem_e_pego() {
    let erro = ler_bytes_com_leitor(gerar_skp(), &opcoes_padrao(), leitor_com_panic_sem_texto())
        .expect_err("deveria virar erro");
    assert!(
        matches!(&erro, Erro::FalhaInterna { detalhe } if detalhe.contains("panic sem texto")),
        "{erro:?}"
    );
}

#[test]
fn leitor_lento_estoura_o_tempo_e_a_thread_para_com_cancelamento() {
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(150),
        ..opcoes_padrao()
    };
    let leitor = leitor_lento(Duration::from_secs(30), true, Arc::clone(&terminou));
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(gerar_skp(), &opcoes, leitor).expect_err("deveria estourar");
    let esperou = inicio.elapsed();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        esperou < Duration::from_secs(2),
        "o chamador esperou {esperou:?}"
    );

    // A thread precisa ver o cancelamento e acabar logo (o leitor de teste olha a cada 5 ms).
    let prazo = Instant::now() + Duration::from_secs(5);
    while !terminou.load(Ordering::SeqCst) && Instant::now() < prazo {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        terminou.load(Ordering::SeqCst),
        "a thread não viu o cancelamento"
    );
}

#[test]
fn cancelamento_do_chamador_larga_a_espera_em_pouco_tempo() {
    let sinal = Arc::new(AtomicBool::new(false));
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        cancelamento: Some(Arc::clone(&sinal)),
        ..opcoes_padrao()
    };
    let leitor = leitor_lento(Duration::from_secs(30), true, Arc::clone(&terminou));
    let disparo = Arc::clone(&sinal);
    let aciona = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        disparo.store(true, Ordering::SeqCst);
    });
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(gerar_skp(), &opcoes, leitor).expect_err("deveria cancelar");
    let esperou = inicio.elapsed();
    aciona.join().expect("disparo");
    assert_eq!(erro, Erro::Cancelado);
    assert!(
        esperou < Duration::from_secs(1),
        "cancelar demorou {esperou:?}"
    );
    let prazo = Instant::now() + Duration::from_secs(5);
    while !terminou.load(Ordering::SeqCst) && Instant::now() < prazo {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        terminou.load(Ordering::SeqCst),
        "a thread não parou depois do cancelamento"
    );
}

#[test]
fn arquivo_maior_que_o_limite_e_recusado_antes_de_ler() {
    let bytes = gerar_skp();
    let tamanho = bytes.len() as u64;
    let opcoes = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(bytes.clone(), &opcoes).expect_err("deveria recusar");
    assert_eq!(
        erro,
        Erro::ArquivoGrande {
            tamanho,
            limite: 100
        }
    );

    let pasta = std::env::temp_dir().join(format!("leitor_skp_limite_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("pasta");
    let caminho = pasta.join("grande.skp");
    std::fs::write(&caminho, &bytes).expect("gravar");
    let erro = ler_arquivo(&caminho, &opcoes).expect_err("deveria recusar pelo disco");
    assert_eq!(
        erro,
        Erro::ArquivoGrande {
            tamanho,
            limite: 100
        }
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

/// Cria um arquivo esparso de `tamanho` bytes numa pasta temporária própria do teste.
fn arquivo_esparso(nome: &str, tamanho: u64) -> (std::path::PathBuf, std::path::PathBuf) {
    let pasta = std::env::temp_dir().join(format!("leitor_skp_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("pasta");
    let caminho = pasta.join(format!("{nome}.skp"));
    let arquivo = std::fs::File::create(&caminho).expect("criar");
    arquivo.set_len(tamanho).expect("arquivo esparso");
    drop(arquivo);
    (pasta, caminho)
}

/// Cabeçalho de um clássico (até 2020): o marcador `FF FE FF 0E` e a versão 20 em UTF-16, como em `lib.rs`.
fn cabecalho_classico() -> Vec<u8> {
    let mut bytes = vec![0xff, 0xfe, 0xff, 0x0e, 0xff, 0xfe, 0xff, 0x08];
    bytes.extend("{20.0.0}".encode_utf16().flat_map(u16::to_le_bytes));
    bytes.extend_from_slice(&[0, 0]);
    bytes
}

#[test]
fn arquivo_de_480_mb_nao_e_recusado_pelo_tamanho() {
    // Um projeto de 480 MB cabe no limite de 500 MB (passava do antigo, de 256 MB) e tem de chegar
    // à leitura. Zeros não são .skp: o erro tem de ser o de cabeçalho (`ArquivoInvalido`), não o de
    // tamanho.
    let (pasta, caminho) = arquivo_esparso("480mb", 480 * 1024 * 1024);
    let resultado = ler_arquivo(&caminho, &opcoes_padrao());
    let _ = std::fs::remove_dir_all(&pasta);
    let erro = resultado.expect_err("zeros não são um .skp");
    assert!(matches!(erro, Erro::ArquivoInvalido { .. }), "{erro:?}");
}

#[test]
fn arquivo_acima_de_500_mb_e_recusado_antes_de_ler() {
    let tamanho: u64 = 500 * 1024 * 1024 + 1;
    let (pasta, caminho) = arquivo_esparso("500mb_mais_1", tamanho);
    let resultado = ler_arquivo(&caminho, &opcoes_padrao());
    let _ = std::fs::remove_dir_all(&pasta);
    let erro = resultado.expect_err("passa de 500 MB: recusado");
    assert_eq!(
        erro,
        Erro::ArquivoGrande {
            tamanho: 524_288_001,
            limite: 524_288_000
        }
    );
}

#[test]
fn arquivo_de_exatos_500_mb_nao_e_recusado_pelo_tamanho() {
    // No limite (igual, não maior) passa da conferência de tamanho: zeros dão o erro de cabeçalho.
    let (pasta, caminho) = arquivo_esparso("500mb_exatos", 500 * 1024 * 1024);
    let resultado = ler_arquivo(&caminho, &opcoes_padrao());
    let _ = std::fs::remove_dir_all(&pasta);
    let erro = resultado.expect_err("zeros não são um .skp");
    assert!(matches!(erro, Erro::ArquivoInvalido { .. }), "{erro:?}");
}

#[test]
fn arquivo_classico_usa_o_limite_do_classico() {
    // Clássico de 200 bytes com `tamanho_maximo_classico` de 100: recusado pelo tamanho, por bytes e por
    // arquivo do disco, e `memoria_estimada` não estima. O mesmo tamanho em VFF não é recusado pelo tamanho.
    let mut classico = cabecalho_classico();
    classico.resize(200, 0);
    let opcoes = Opcoes {
        tamanho_maximo_classico: 100,
        ..opcoes_padrao()
    };
    let esperado = Erro::ArquivoGrande {
        tamanho: 200,
        limite: 100,
    };
    assert_eq!(
        ler_bytes(classico.clone(), &opcoes).expect_err("classico acima do limite"),
        esperado
    );
    assert_eq!(
        leitor_skp::memoria_estimada(&classico, &opcoes),
        None,
        "clássico acima do limite não estima"
    );

    let (pasta, caminho) = arquivo_esparso("classico_200", 0);
    std::fs::write(&caminho, &classico).expect("gravar");
    let resultado = ler_arquivo(&caminho, &opcoes);
    let _ = std::fs::remove_dir_all(&pasta);
    assert_eq!(resultado.expect_err("classico do disco"), esperado);

    let mut vff = vec![0xff, 0xfe, 0xff, 0x0e];
    vff.resize(200, 0);
    let erro = ler_bytes(vff.clone(), &opcoes).expect_err("zeros não são um .skp");
    assert!(!matches!(erro, Erro::ArquivoGrande { .. }), "{erro:?}");
    assert!(
        leitor_skp::memoria_estimada(&vff, &opcoes).is_some(),
        "o mesmo tamanho em VFF não é recusado pelo tamanho"
    );
}

#[test]
fn arquivo_classico_de_256_mb_mais_1_e_recusado_com_o_limite_do_classico() {
    // Com os padrões, o clássico segue no limite de 256 MB; o VFF do mesmo tamanho passaria (limite de 500 MB).
    let tamanho: u64 = 256 * 1024 * 1024 + 1;
    let (pasta, caminho) = arquivo_esparso("classico_256mb_mais_1", 0);
    let mut arquivo = std::fs::OpenOptions::new()
        .write(true)
        .open(&caminho)
        .expect("abrir");
    std::io::Write::write_all(&mut arquivo, &cabecalho_classico()).expect("cabeçalho");
    arquivo.set_len(tamanho).expect("tamanho esparso");
    drop(arquivo);
    let resultado = ler_arquivo(&caminho, &opcoes_padrao());
    let _ = std::fs::remove_dir_all(&pasta);
    let erro = resultado.expect_err("clássico passa de 256 MB: recusado");
    assert_eq!(
        erro,
        Erro::ArquivoGrande {
            tamanho: 268_435_457,
            limite: 268_435_456
        }
    );
}

#[test]
fn limite_de_triangulos_recusa_com_erro_claro() {
    let opcoes = Opcoes {
        triangulos_maximos: 1,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_skp(), &opcoes).expect_err("deveria recusar");
    assert_eq!(
        erro,
        Erro::LimiteExcedido {
            grandeza: Grandeza::Triangulos,
            quantidade: 8,
            limite: 1
        }
    );
    assert!(erro.to_string().contains("8 triângulos"), "{erro}");
}

#[test]
fn limite_de_instancias_recusa() {
    let opcoes = Opcoes {
        instancias_maximas: 1,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_skp(), &opcoes).expect_err("deveria recusar");
    assert_eq!(
        erro,
        Erro::LimiteExcedido {
            grandeza: Grandeza::Instancias,
            quantidade: 2,
            limite: 1
        }
    );
}

#[test]
fn limites_de_texturas_recusam() {
    let sem_textura = Opcoes {
        texturas_maximas: 0,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_chapa_texturizada(), &sem_textura).expect_err("deveria recusar");
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                grandeza: Grandeza::Texturas,
                ..
            }
        ),
        "{erro:?}"
    );

    let poucos_bytes = Opcoes {
        bytes_texturas_maximos: 10,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_chapa_texturizada(), &poucos_bytes).expect_err("deveria recusar");
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                grandeza: Grandeza::BytesTextura,
                ..
            }
        ),
        "{erro:?}"
    );
}

#[test]
fn arquivo_inexistente_e_pasta_viram_erro_de_disco() {
    let inexistente = std::env::temp_dir().join("leitor_skp_nao_existe_xyz.skp");
    let erro = ler_arquivo(&inexistente, &opcoes_padrao()).expect_err("deveria recusar");
    assert!(
        matches!(erro, Erro::NaoAbriu { tipo } if tipo == std::io::ErrorKind::NotFound),
        "{erro:?}"
    );

    let pasta = std::env::temp_dir();
    let erro = ler_arquivo(&pasta, &opcoes_padrao()).expect_err("pasta não é arquivo");
    assert_eq!(erro, Erro::NaoEArquivo);
}

#[test]
fn limite_de_definicoes_recusa_com_erro_claro() {
    // `gerar_skp` tem duas definições: a raiz e a "Caixa".
    let opcoes = Opcoes {
        definicoes_maximas: 1,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_skp(), &opcoes).expect_err("deveria recusar");
    assert_eq!(
        erro,
        Erro::LimiteExcedido {
            grandeza: Grandeza::Definicoes,
            quantidade: 2,
            limite: 1
        }
    );
    assert!(erro.to_string().contains("2 definições"), "{erro}");
}

#[test]
fn limite_de_instancias_corta_a_montagem_antes_do_fim() {
    // Cadeia de 2^14 - 1 = 16.383 instâncias. Com o limite em 1.000, a montagem tem de parar ao
    // passar dele (no relato de progresso seguinte), e não montar as 16.383 para só depois recusar.
    let bytes = gerar_cadeia(13, 2);
    let total = ler_bytes(bytes.clone(), &opcoes_padrao())
        .expect("a cadeia lê sem limite")
        .relatorio
        .instancias;
    assert_eq!(total, 16_383, "a cadeia de 13 níveis tem 16.383 instâncias");

    let opcoes = Opcoes {
        instancias_maximas: 1000,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(bytes, &opcoes).expect_err("deveria recusar");
    match erro {
        Erro::LimiteDuranteLeitura {
            grandeza: Grandeza::Instancias,
            quantidade_minima,
            limite: 1000,
        } => assert!(
            quantidade_minima > 1000 && quantidade_minima < total as u64,
            "a montagem devia parar antes do fim: parou com {quantidade_minima} de {total}"
        ),
        outro => panic!("esperava LimiteDuranteLeitura, veio {outro:?}"),
    }
}

#[test]
fn estrutura_profunda_demais_e_recusada_como_estrutura_nao_como_arquivo_invalido() {
    // 258 níveis de componente: a OpenSKP recusa passando de 256. O arquivo é válido, só grande demais.
    let erro = ler_bytes(gerar_cadeia(258, 1), &opcoes_padrao()).expect_err("deveria recusar");
    assert!(matches!(erro, Erro::EstruturaRecusada { .. }), "{erro:?}");
    assert!(
        erro.to_string().contains("recusado por segurança"),
        "{erro}"
    );
    assert!(
        erro.detalhe_tecnico()
            .is_some_and(|d| d.contains("nesting depth")),
        "{erro:?}"
    );
}

#[test]
fn ler_como_cena_respeita_os_mesmos_limites() {
    let poucos_triangulos = Opcoes {
        triangulos_maximos: 1,
        ..opcoes_padrao()
    };
    let erro = ler_como_cena(gerar_skp(), &poucos_triangulos).expect_err("deveria recusar");
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                grandeza: Grandeza::Triangulos,
                ..
            }
        ),
        "{erro:?}"
    );

    let pequeno = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes_padrao()
    };
    let erro = ler_como_cena(gerar_skp(), &pequeno).expect_err("deveria recusar");
    assert!(matches!(erro, Erro::ArquivoGrande { .. }), "{erro:?}");
}

#[test]
fn prazo_infinito_nao_derruba_o_chamador() {
    // `Duration::MAX` estoura o `Instant` ao somar: antes da correção, a thread de quem chamou dava panic.
    let opcoes = Opcoes {
        tempo_maximo: Duration::MAX,
        ..opcoes_padrao()
    };
    let leitura = ler_bytes(gerar_skp(), &opcoes).expect("sem prazo, a leitura termina");
    assert_eq!(leitura.relatorio.instancias, 2);
}

#[test]
fn prazo_zero_esgota_de_imediato() {
    let opcoes = Opcoes {
        tempo_maximo: Duration::ZERO,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_skp(), &opcoes).expect_err("prazo zero devia esgotar");
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
}

#[test]
fn zero_leituras_simultaneas_recusa_toda_leitura_sem_criar_thread() {
    // Sem nenhuma vaga, `Ocupado` sai antes de qualquer thread. Não mexe no contador global.
    let opcoes = Opcoes {
        leituras_simultaneas_maximas: 0,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(gerar_skp(), &opcoes).expect_err("zero vagas recusa");
    assert_eq!(erro, Erro::Ocupado);
}

#[test]
fn a_leitura_espera_a_thread_sair() {
    let saiu = Arc::new(AtomicBool::new(false));
    let deu_erro = ler_bytes_com_leitor(
        gerar_skp(),
        &opcoes_padrao(),
        leitor_de_saida_lenta(Duration::from_millis(200), Arc::clone(&saiu)),
    )
    .is_err();
    assert!(deu_erro, "a leitura deveria devolver erro");
    assert!(
        saiu.load(Ordering::SeqCst),
        "a leitura devolveu antes de a thread de leitura sair"
    );
}
