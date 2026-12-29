//! Erros do leitor: tudo o que pode dar errado sem derrubar o processo.

mod comum;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use acadrust::types::DxfVersion;
use comum::{
    VERSOES, documento_de_teste, documento_grande, gravar_dwg, opcoes_de_teste, opcoes_padrao,
};
use leitor_dwg::interno_para_testes::{
    leitor_com_panic, leitor_com_panic_sem_texto, leitor_de_saida_lenta, leitor_lento,
    ler_bytes_com_leitor,
};
use leitor_dwg::{Erro, Opcoes, ler_arquivo, ler_bytes};

fn dwg_2018() -> Vec<u8> {
    gravar_dwg(&documento_de_teste(DxfVersion::AC1032)).expect("gravar DWG 2018")
}

#[test]
fn arquivo_que_nao_e_dwg() {
    for bytes in [
        &b"  0\nSECTION\n  2\nHEADER\n"[..],
        b"PK\x03\x04 isto e um zip",
        b"%PDF-1.7",
        b"AC",
        b"ACABCDEF",
    ] {
        let erro = ler_bytes(bytes, &opcoes_padrao()).unwrap_err();
        assert_eq!(erro, Erro::NaoEDwg, "{bytes:?}");
        assert!(erro.to_string().contains("não é um desenho"));
    }
}

#[test]
fn arquivo_vazio() {
    assert_eq!(
        ler_bytes(Vec::new(), &opcoes_padrao()).unwrap_err(),
        Erro::NaoEDwg
    );
}

#[test]
fn versao_desconhecida() {
    let mut bytes = b"AC1040".to_vec();
    bytes.extend_from_slice(&[0u8; 200]);
    match ler_bytes(bytes, &opcoes_padrao()).unwrap_err() {
        Erro::VersaoNaoSuportada { codigo, mais_nova } => {
            assert_eq!(codigo, "AC1040");
            assert!(mais_nova);
        }
        outro => panic!("esperava versão não suportada, veio {outro:?}"),
    }
    // Versão antiga que a biblioteca não lê (R10): também recusada antes de chamar a acadrust.
    let mut r10 = b"AC1006".to_vec();
    r10.extend_from_slice(&[0u8; 200]);
    assert!(matches!(
        ler_bytes(r10, &opcoes_padrao()).unwrap_err(),
        Erro::VersaoNaoSuportada {
            mais_nova: false,
            ..
        }
    ));
}

#[test]
fn maior_que_o_limite() {
    let bytes = dwg_2018();
    let opcoes = Opcoes {
        tamanho_maximo_arquivo: 1000,
        ..opcoes_padrao()
    };
    assert!(bytes.len() > 1000);
    match ler_bytes(bytes.clone(), &opcoes).unwrap_err() {
        Erro::ArquivoGrande { tamanho, limite } => {
            assert_eq!(tamanho, bytes.len() as u64);
            assert_eq!(limite, 1000);
        }
        outro => panic!("esperava ArquivoGrande, veio {outro:?}"),
    }
}

/// Pasta temporária própria do teste, apagada no fim (sem dependência nova).
struct Pasta(std::path::PathBuf);
impl Pasta {
    fn nova(nome: &str) -> Self {
        let p = std::env::temp_dir().join(format!("leitor_dwg_{nome}_{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn arquivo_em_disco_confere_o_tamanho_antes_de_ler() {
    let pasta = Pasta::nova("tamanho");
    let caminho = pasta.0.join("desenho.dwg");
    std::fs::write(&caminho, dwg_2018()).unwrap();
    let pequeno = Opcoes {
        tamanho_maximo_arquivo: 500,
        ..opcoes_padrao()
    };
    assert!(matches!(
        ler_arquivo(&caminho, &pequeno).unwrap_err(),
        Erro::ArquivoGrande { limite: 500, .. }
    ));
    // Com o limite normal, abre e preenche o tempo de disco.
    let leitura = ler_arquivo(&caminho, &opcoes_de_teste()).unwrap();
    assert!(leitura.relatorio.tempo_disco.is_some());
    assert_eq!(leitura.relatorio.versao_codigo, "AC1032");
    assert_eq!(
        leitura.relatorio.tamanho_arquivo,
        std::fs::metadata(&caminho).unwrap().len()
    );
}

#[test]
fn arquivo_inexistente_diretorio_e_fifo() {
    let pasta = Pasta::nova("inexistente");
    match ler_arquivo(pasta.0.join("nao_existe.dwg"), &opcoes_padrao()).unwrap_err() {
        Erro::NaoAbriu { tipo } => assert_eq!(tipo, std::io::ErrorKind::NotFound),
        outro => panic!("{outro:?}"),
    }
    // Pasta: erro próprio, igual em qualquer sistema.
    let erro = ler_arquivo(&pasta.0, &opcoes_padrao()).unwrap_err();
    assert_eq!(erro, Erro::NaoEArquivo);
    assert!(erro.to_string().contains("não é um arquivo"), "{erro}");
}

/// FIFO: abrir bloquearia para sempre; a conferência dos metadados recusa antes do `open`.
/// O teste roda numa thread com prazo para um defeito aparecer como falha, não como travamento.
#[cfg(unix)]
#[test]
fn fifo_e_recusado_sem_abrir() {
    let pasta = Pasta::nova("fifo");
    let fifo = pasta.0.join("canal.dwg");
    let estado = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("o comando mkfifo precisa existir neste sistema");
    assert!(estado.success(), "mkfifo falhou");
    let (envio, recebimento) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = envio.send(ler_arquivo(&fifo, &opcoes_padrao()));
    });
    let resultado = recebimento
        .recv_timeout(Duration::from_secs(10))
        .expect("ler_arquivo travou num FIFO");
    assert_eq!(resultado.unwrap_err(), Erro::NaoEArquivo);
}

/// O tamanho dos metadados (0, no procfs) não bate com o que se lê: o arquivo "mudou", e não
/// virou um `NaoEDwg` por ter sido cortado em 1 byte.
#[cfg(target_os = "linux")]
#[test]
fn tamanho_dos_metadados_diferente_do_lido() {
    let erro = ler_arquivo("/proc/self/status", &opcoes_padrao()).unwrap_err();
    assert_eq!(erro, Erro::ArquivoMudou, "{erro:?}");
}

/// Arquivo que passa do limite na leitura (metadados mentem): a leitura para em `limite + 1`.
#[cfg(target_os = "linux")]
#[test]
fn leitura_maior_que_o_limite_mesmo_com_metadados_pequenos() {
    let pequeno = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes_padrao()
    };
    let erro = ler_arquivo("/proc/self/status", &pequeno).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::ArquivoGrande {
                tamanho: 101,
                limite: 100
            }
        ),
        "{erro:?}"
    );
}

#[test]
fn entidades_demais() {
    let opcoes = Opcoes {
        entidades_maximas: 5,
        ..opcoes_de_teste()
    };
    match ler_bytes(dwg_2018(), &opcoes).unwrap_err() {
        Erro::EntidadesDemais { quantidade, limite } => {
            assert_eq!(limite, 5);
            assert!(quantidade > 5);
        }
        outro => panic!("{outro:?}"),
    }
}

#[test]
fn total_descomprimido_pequeno_demais() {
    let opcoes = Opcoes {
        total_descomprimido_maximo: 1024,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(dwg_2018(), &opcoes).unwrap_err();
    assert!(
        matches!(erro, Erro::ConteudoGrande { limite: 1024 }),
        "esperava ConteudoGrande, veio {erro:?} / {:?}",
        erro.detalhe_tecnico()
    );
}

/// Limite de 64 KiB: maior que as primeiras seções e menor que a de objetos. Em todas as
/// versões o estouro tem que sair como `ConteudoGrande` (e não como "arquivo danificado", que
/// era o que a checagem de tamanho por seção produzia nas versões 2004 em diante).
#[test]
fn secao_maior_que_o_limite_e_conteudo_grande_em_todas_as_versoes() {
    for &(versao, codigo, nome) in VERSOES {
        let bytes =
            gravar_dwg(&documento_grande(versao, 400)).unwrap_or_else(|e| panic!("{nome}: {e}"));
        assert_eq!(&bytes[..6], codigo.as_bytes());
        // Sem o limite apertado, o arquivo abre.
        ler_bytes(bytes.clone(), &opcoes_de_teste()).unwrap_or_else(|e| {
            panic!(
                "{nome}: o arquivo deveria abrir: {e} {:?}",
                e.detalhe_tecnico()
            )
        });
        let opcoes = Opcoes {
            total_descomprimido_maximo: 64 * 1024,
            ..opcoes_padrao()
        };
        let erro = ler_bytes(bytes, &opcoes).unwrap_err();
        assert!(
            matches!(erro, Erro::ConteudoGrande { limite } if limite == 64 * 1024),
            "{nome} ({codigo}): esperava ConteudoGrande, veio {erro:?} / {:?}",
            erro.detalhe_tecnico()
        );
    }
}

#[test]
fn tempo_esgotado_com_leitor_lento_que_ignora_o_cancelamento() {
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(100),
        ..opcoes_padrao()
    };
    let leitor = leitor_lento(Duration::from_secs(3), false, Arc::clone(&terminou));
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(dwg_2018(), &opcoes, leitor).unwrap_err();
    let gasto = inicio.elapsed();
    assert_eq!(
        erro,
        Erro::TempoEsgotado {
            limite: Duration::from_millis(100)
        }
    );
    assert!(
        gasto < Duration::from_secs(2),
        "o chamador esperou {gasto:?}"
    );
    assert!(
        !terminou.load(Ordering::SeqCst),
        "a thread não deveria ter acabado ainda"
    );
    assert!(erro.to_string().contains("foi interrompida"));
}

#[test]
fn tempo_esgotado_cancela_o_leitor_que_respeita_o_cancelamento() {
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(50),
        ..opcoes_padrao()
    };
    let leitor = leitor_lento(Duration::from_secs(60), true, Arc::clone(&terminou));
    let erro = ler_bytes_com_leitor(dwg_2018(), &opcoes, leitor).unwrap_err();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }));
    let limite = Instant::now() + Duration::from_secs(5);
    while !terminou.load(Ordering::SeqCst) && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        terminou.load(Ordering::SeqCst),
        "a thread de leitura não parou depois do tempo esgotado"
    );
}

#[test]
fn panic_vira_erro_e_o_processo_segue() {
    let erro = ler_bytes_com_leitor(
        dwg_2018(),
        &opcoes_padrao(),
        leitor_com_panic("índice fora do limite 77"),
    )
    .unwrap_err();
    match &erro {
        Erro::Danificado { detalhe } => {
            assert!(detalhe.contains("índice fora do limite 77"), "{detalhe}")
        }
        outro => panic!("{outro:?}"),
    }
    assert!(erro.detalhe_tecnico().unwrap().contains("77"));
    let tela = erro.to_string();
    assert!(tela.contains("danificado"), "{tela}");
    assert!(
        !tela.contains("77") && !tela.to_lowercase().contains("panic"),
        "{tela}"
    );

    // Panic com carga que não é texto.
    let erro = ler_bytes_com_leitor(dwg_2018(), &opcoes_padrao(), leitor_com_panic_sem_texto())
        .unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }));

    // O processo continua e uma leitura normal logo depois funciona.
    let leitura = ler_bytes(dwg_2018(), &opcoes_de_teste()).expect("leitura depois do panic");
    assert!(leitura.relatorio.total_entidades() > 0);
}

#[test]
fn varios_panics_seguidos_e_em_paralelo() {
    let fios: Vec<_> = (0..8)
        .map(|i| {
            std::thread::spawn(move || {
                for _ in 0..3 {
                    let erro = ler_bytes_com_leitor(
                        dwg_2018(),
                        &opcoes_padrao(),
                        leitor_com_panic("falha de teste"),
                    )
                    .unwrap_err();
                    assert!(matches!(erro, Erro::Danificado { .. }), "fio {i}");
                }
            })
        })
        .collect();
    for fio in fios {
        fio.join().expect("o fio de teste não pode cair");
    }
}

#[test]
fn lixo_depois_da_assinatura_nao_derruba() {
    // Assinatura boa e o resto sem sentido: Ok (modo tolerante) ou Err, nunca queda.
    for codigo in [
        "AC1032", "AC1027", "AC1024", "AC1021", "AC1018", "AC1015", "AC1014", "AC1012", "AC1009",
    ] {
        let mut bytes = codigo.as_bytes().to_vec();
        bytes.extend((0..4000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8));
        let _ = ler_bytes(bytes, &opcoes_de_teste());
    }
}

#[test]
fn a_leitura_espera_a_thread_sair() {
    let saiu = Arc::new(AtomicBool::new(false));
    let deu_erro = ler_bytes_com_leitor(
        dwg_2018(),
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
