//! Erros do leitor: tudo o que pode dar errado sem derrubar o processo, e as mensagens que vão para
//! a tela, sem caminho nem nome de arquivo.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use leitor_rvt::interno_para_testes::{
    classificar_versao, leitor_com_panic, leitor_com_panic_sem_texto, leitor_de_saida_lenta,
    leitor_lento, ler_bytes_com_leitor,
};
use leitor_rvt::{Confianca, Erro, Opcoes, ler_arquivo, ler_bytes};

const ASSINATURA_OLE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

fn amostra(nome: &str) -> Vec<u8> {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome);
    std::fs::read(&caminho).unwrap_or_else(|e| panic!("amostra {nome} ilegível: {e}"))
}

/// Opções de teste: sem a trava de uma leitura por vez (os testes deste binário rodam em paralelo).
fn opcoes_de_teste() -> Opcoes {
    Opcoes {
        leituras_simultaneas_maximas: 64,
        ..Opcoes::default()
    }
}

/// Pasta temporária única para este teste (quem chama a apaga no fim).
fn pasta_de_teste(nome: &str) -> PathBuf {
    let pasta =
        std::env::temp_dir().join(format!("leitor_rvt_erros_{}_{nome}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("criar pasta de teste");
    pasta
}

/// Troca, no diretório do contêiner, o nome do fluxo `antigo` por `novo` (UTF-16, mesmo tamanho).
/// O nome antigo tem que aparecer uma vez só.
fn trocar_nome_de_fluxo(mut bytes: Vec<u8>, antigo: &str, novo: &str) -> Vec<u8> {
    assert_eq!(
        antigo.encode_utf16().count(),
        novo.encode_utf16().count(),
        "os nomes têm que ter o mesmo tamanho"
    );
    let antigo: Vec<u8> = antigo.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let novo: Vec<u8> = novo.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let posicoes: Vec<usize> = bytes
        .windows(antigo.len())
        .enumerate()
        .filter(|(_, janela)| *janela == antigo.as_slice())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        posicoes.len(),
        1,
        "o nome do fluxo deve aparecer uma vez no diretório"
    );
    bytes[posicoes[0]..posicoes[0] + novo.len()].copy_from_slice(&novo);
    bytes
}

/// O projeto de amostra com o nome do fluxo `BasicFileInfo` trocado no diretório: um contêiner OLE
/// de verdade, sem o fluxo que faz dele um projeto do Revit.
fn ole_sem_fluxo_do_revit() -> Vec<u8> {
    trocar_nome_de_fluxo(
        amostra("architectural-2024.rvt"),
        "BasicFileInfo",
        "XasicFileInfo",
    )
}

/// O projeto de amostra com o fluxo `PartAtom` trocado no diretório: como um projeto real do Revit,
/// que não tem esse fluxo.
fn projeto_sem_partatom() -> Vec<u8> {
    trocar_nome_de_fluxo(amostra("architectural-2024.rvt"), "PartAtom", "XartAtom")
}

/// Um DEFLATE de blocos de código fixo: um literal e `repeticoes` cópias de comprimento 258 a
/// distância 1, que valem 258 bytes cada e custam 13 bits. Sai com `tamanho` bytes; o que sobra
/// depois do fim do bloco fica zerado.
fn bomba_deflate(repeticoes: usize, tamanho: usize) -> Vec<u8> {
    // Cabeçalho do bloco, LSB primeiro: BFINAL = 1 e BTYPE = 01 (código fixo).
    let mut bits: Vec<u8> = vec![1, 1, 0];
    codigo_de_huffman(&mut bits, 0x30 + 0x41, 8); // literal 'A' (0x41)
    for _ in 0..repeticoes {
        codigo_de_huffman(&mut bits, 0xC0 + 5, 8); // símbolo 285: comprimento 258, sem extra
        codigo_de_huffman(&mut bits, 0, 5); // distância 1 (código 0), sem extra
    }
    codigo_de_huffman(&mut bits, 0, 7); // símbolo 256: fim do bloco
    let mut bytes = vec![0u8; tamanho];
    for (i, bit) in bits.iter().enumerate() {
        bytes[i / 8] |= bit << (i % 8);
    }
    bytes
}

/// Um código de Huffman entra nos bits do mais significativo para o menos significativo (regra do
/// DEFLATE), ao contrário dos campos extras, que entram do menos significativo.
fn codigo_de_huffman(bits: &mut Vec<u8>, codigo: u32, tamanho: u32) {
    bits.extend((0..tamanho).rev().map(|i| ((codigo >> i) & 1) as u8));
}

/// Fluxo que infla muito: no lugar do corpo de cada cabeçalho gzip que sobra num setor (até o fim
/// do setor, para não tocar outro fluxo), um DEFLATE que sai de um setor para dezenas de KB. Com o
/// limite de 16 KB por fluxo, a leitura tem que cortar (ou recusar), sem pânico e sem passar do tempo.
#[test]
fn fluxo_que_infla_muito_nao_passa_do_limite() {
    let opcoes = Opcoes {
        conteudo_maximo_por_fluxo: 16 * 1024,
        ..opcoes_de_teste()
    };
    let (mut cortados, mut outros) = (0usize, 0usize);
    for nome in ["architectural-2024.rvt", "structural-2023.rvt"] {
        let base = amostra(nome);
        let setor = 1usize << u16::from_le_bytes([base[0x1E], base[0x1F]]);
        for inicio in setor..base.len().saturating_sub(3) {
            if base[inicio..inicio + 3] != [0x1F, 0x8B, 0x08] {
                continue;
            }
            let fim = (inicio / setor + 1) * setor;
            if fim > base.len() || fim - inicio < 210 {
                continue;
            }
            // O corpo vai do fim do cabeçalho gzip de 10 bytes até o fim do setor.
            let corpo = fim - inicio - 10;
            let mut bytes = base.clone();
            bytes[inicio + 10..fim].copy_from_slice(&bomba_deflate((corpo * 8 - 18) / 13, corpo));
            match ler_bytes(bytes, &opcoes) {
                Err(Erro::ConteudoGrande { .. }) => cortados += 1,
                Err(Erro::TempoEsgotado { .. }) => {
                    panic!("{nome}: o fluxo que infla muito passou do tempo")
                }
                Err(Erro::Danificado { detalhe }) if detalhe.starts_with("panic") => {
                    panic!("{nome}: o fluxo que infla muito derrubou a leitura: {detalhe}")
                }
                _ => outros += 1,
            }
        }
    }
    println!("fluxo que infla muito: {cortados} cortados pelo limite, {outros} sem corte");
    assert!(
        cortados > 0,
        "nenhum fluxo inflado foi cortado pelo limite: o teste não prova nada"
    );
}

#[test]
fn pasta_no_lugar_de_arquivo_nao_e_arquivo() {
    let pasta = pasta_de_teste("pasta");
    let erro = ler_arquivo(&pasta, &opcoes_de_teste()).unwrap_err();
    assert_eq!(erro, Erro::NaoEArquivo);
    let _ = std::fs::remove_dir_all(&pasta);
}

/// FIFO no lugar do arquivo: só é recusado antes do `open`, que bloquearia sem escritor.
#[cfg(unix)]
#[test]
fn fifo_no_lugar_de_arquivo_nao_e_arquivo() {
    let pasta = pasta_de_teste("fifo");
    let caminho = pasta.join("fifo.rvt");
    let criado = std::process::Command::new("mkfifo").arg(&caminho).status();
    if !criado.is_ok_and(|status| status.success()) {
        println!("mkfifo indisponível: teste de FIFO NÃO rodou.");
        let _ = std::fs::remove_dir_all(&pasta);
        return;
    }
    let erro = ler_arquivo(&caminho, &opcoes_de_teste()).unwrap_err();
    assert_eq!(erro, Erro::NaoEArquivo);
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn arquivo_que_nao_existe_nao_abriu() {
    let pasta = pasta_de_teste("inexistente");
    let caminho = pasta.join("nao-existe.rvt");
    let erro = ler_arquivo(&caminho, &opcoes_de_teste()).unwrap_err();
    assert_eq!(
        erro,
        Erro::NaoAbriu {
            tipo: ErrorKind::NotFound
        }
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn arquivo_vazio_nao_e_revit() {
    assert_eq!(
        ler_bytes(Vec::new(), &opcoes_de_teste()).unwrap_err(),
        Erro::NaoERevit
    );
    let pasta = pasta_de_teste("vazio");
    let caminho = pasta.join("vazio.rvt");
    std::fs::write(&caminho, b"").expect("gravar arquivo vazio");
    assert_eq!(
        ler_arquivo(&caminho, &opcoes_de_teste()).unwrap_err(),
        Erro::NaoERevit
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn bytes_que_nao_sao_contener_ole_nao_sao_revit() {
    for bytes in [&b"%PDF-1.7 isto nao e revit"[..], b"PK\x03\x04 zip"] {
        assert_eq!(
            ler_bytes(bytes, &opcoes_de_teste()).unwrap_err(),
            Erro::NaoERevit,
            "{bytes:?}"
        );
    }
}

#[test]
fn so_a_assinatura_e_arquivo_danificado() {
    let erro = ler_bytes(ASSINATURA_OLE.to_vec(), &opcoes_de_teste()).unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
}

#[test]
fn ole_que_nao_e_revit() {
    let erro = ler_bytes(ole_sem_fluxo_do_revit(), &opcoes_de_teste()).unwrap_err();
    assert_eq!(erro, Erro::NaoERevit, "{erro:?}");
}

/// Projeto real do Revit não tem `PartAtom`. A checagem de assinatura da `rvt` exige esse fluxo, e
/// por isso recusava todos os projetos reais: o que define o projeto é o `BasicFileInfo`.
#[test]
fn projeto_sem_partatom_ainda_e_revit() {
    let leitura = ler_bytes(projeto_sem_partatom(), &opcoes_de_teste())
        .expect("projeto do Revit sem PartAtom tem que abrir");
    assert_eq!(leitura.relatorio.ano, 2024);
}

#[test]
fn arquivo_acima_do_limite_de_tamanho() {
    let bytes = amostra("architectural-2024.rvt");
    let tamanho = bytes.len() as u64;
    let opcoes = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes_de_teste()
    };
    assert_eq!(
        ler_bytes(bytes, &opcoes).unwrap_err(),
        Erro::ArquivoGrande {
            tamanho,
            limite: 100
        }
    );
}

/// O mesmo limite, mas pelo disco: `ler_arquivo` recusa pelos metadados, antes de ler o conteúdo.
#[test]
fn arquivo_grande_pelo_disco_nao_e_lido_inteiro() {
    let pasta = pasta_de_teste("grande");
    let caminho = pasta.join("grande.rvt");
    std::fs::write(&caminho, amostra("architectural-2024.rvt")).expect("gravar arquivo de teste");
    let tamanho = std::fs::metadata(&caminho)
        .expect("metadados do arquivo de teste")
        .len();
    let opcoes = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes_de_teste()
    };
    assert_eq!(
        ler_arquivo(&caminho, &opcoes).unwrap_err(),
        Erro::ArquivoGrande {
            tamanho,
            limite: 100
        }
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn ifc_acima_do_limite_vira_conteudo_grande() {
    let opcoes = Opcoes {
        ifc_maximo: 100,
        ..opcoes_de_teste()
    };
    let erro = ler_bytes(amostra("architectural-2024.rvt"), &opcoes).unwrap_err();
    assert_eq!(erro, Erro::ConteudoGrande { limite: 100 }, "{erro:?}");
}

#[test]
fn fluxo_acima_do_limite_nao_sai_pela_metade() {
    let opcoes = Opcoes {
        conteudo_maximo_por_fluxo: 1,
        ..opcoes_de_teste()
    };
    let erro = ler_bytes(amostra("architectural-2024.rvt"), &opcoes).unwrap_err();
    assert_eq!(erro, Erro::ConteudoGrande { limite: 1 }, "{erro:?}");
}

#[test]
fn tempo_esgotado_cancela_a_leitura() {
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(50),
        ..opcoes_de_teste()
    };
    let leitor = leitor_lento(Duration::from_secs(5), true, Arc::clone(&terminou));
    let inicio = Instant::now();
    let erro =
        ler_bytes_com_leitor(amostra("architectural-2024.rvt"), &opcoes, leitor).unwrap_err();
    assert_eq!(
        erro,
        Erro::TempoEsgotado {
            limite: Duration::from_millis(50)
        }
    );
    assert!(
        inicio.elapsed() < Duration::from_secs(4),
        "{:?}",
        inicio.elapsed()
    );
    // Cancelada, a thread termina logo depois do próximo ponto de consulta.
    let limite = Instant::now() + Duration::from_secs(10);
    while !terminou.load(Ordering::SeqCst) && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        terminou.load(Ordering::SeqCst),
        "a leitura cancelada não terminou"
    );
}

#[test]
fn panic_na_biblioteca_vira_danificado_com_detalhe_tecnico() {
    let erro = ler_bytes_com_leitor(
        amostra("architectural-2024.rvt"),
        &opcoes_de_teste(),
        leitor_com_panic("falha de teste"),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
    assert!(
        erro.detalhe_tecnico()
            .is_some_and(|detalhe| detalhe.contains("falha de teste")),
        "{erro:?}"
    );
    assert!(!erro.to_string().contains("falha de teste"), "{erro}");
}

#[test]
fn panic_sem_texto_vira_danificado() {
    let erro = ler_bytes_com_leitor(
        amostra("architectural-2024.rvt"),
        &opcoes_de_teste(),
        leitor_com_panic_sem_texto(),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
    assert!(
        erro.detalhe_tecnico()
            .is_some_and(|detalhe| detalhe.contains("panic sem texto")),
        "{erro:?}"
    );
}

#[test]
fn versao_sem_ano_ou_antiga_ou_nao_declarada() {
    assert_eq!(
        classificar_versao(None).unwrap_err(),
        Erro::VersaoDesconhecida
    );
    assert_eq!(
        classificar_versao(Some(2007)).unwrap_err(),
        Erro::VersaoNaoLida { ano: 2007 }
    );
    assert_eq!(
        classificar_versao(Some(2030)).unwrap_err(),
        Erro::VersaoNaoLida { ano: 2030 }
    );
}

#[test]
fn confianca_segue_a_matriz_da_rvt() {
    assert_eq!(classificar_versao(Some(2023)), Ok(Confianca::Parcial));
    assert_eq!(classificar_versao(Some(2024)), Ok(Confianca::Parcial));
    assert_eq!(classificar_versao(Some(2025)), Ok(Confianca::Parcial));
    assert_eq!(classificar_versao(Some(2019)), Ok(Confianca::Experimental));
}

#[test]
fn mensagens_nao_vazam_caminho_nem_termo_interno() {
    let erros = [
        Erro::NaoAbriu {
            tipo: ErrorKind::NotFound,
        },
        Erro::NaoEArquivo,
        Erro::ArquivoMudou,
        Erro::Ocupado,
        Erro::NaoERevit,
        Erro::VersaoDesconhecida,
        Erro::VersaoNaoLida { ano: 2007 },
        Erro::ArquivoGrande {
            tamanho: 600 << 20,
            limite: 500 << 20,
        },
        Erro::ConteudoGrande { limite: 256 << 20 },
        Erro::Danificado {
            detalhe: "panic em RevitFile::open no caminho /pasta/projeto.rvt".into(),
        },
        Erro::TempoEsgotado {
            limite: Duration::from_secs(180),
        },
        Erro::TempoEsgotado {
            limite: Duration::from_millis(50),
        },
    ];
    for erro in erros {
        let texto = erro.to_string();
        for proibido in [
            "rvt",
            "panic",
            "CFB",
            "OLE",
            "RevitFile",
            "handle",
            "architectural",
            "structural",
            "projeto.rvt",
            "/",
            "\\",
        ] {
            assert!(!texto.contains(proibido), "{texto}");
        }
    }
}

#[test]
fn a_leitura_espera_a_thread_sair() {
    let saiu = Arc::new(AtomicBool::new(false));
    let deu_erro = ler_bytes_com_leitor(
        amostra("architectural-2024.rvt"),
        &opcoes_de_teste(),
        leitor_de_saida_lenta(Duration::from_millis(200), Arc::clone(&saiu)),
    )
    .is_err();
    assert!(deu_erro, "a leitura deveria devolver erro");
    assert!(
        saiu.load(Ordering::SeqCst),
        "a leitura devolveu antes de a thread de leitura sair"
    );
}
