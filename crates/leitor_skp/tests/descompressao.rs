//! Bomba de descompressão: um VFF cujo ZIP interno **declara** tamanhos descomprimidos enormes, com
//! poucos bytes de verdade. A conferência é pelos tamanhos declarados, antes de a OpenSKP descomprimir
//! qualquer coisa, e tem de recusar antes de a thread de leitura existir.
//!
//! Nada aqui vem de arquivo externo: o ZIP é montado pelo `write_zip` da OpenSKP e os tamanhos são
//! reescritos nos cabeçalhos (diretório central no deslocamento 24, cabeçalho local no 22).

mod comum;

use std::time::{Duration, Instant};

use comum::opcoes_padrao;
use leitor_skp::interno_para_testes::{leitor_com_panic, ler_bytes_com_leitor};
use leitor_skp::{Erro, Grandeza, Opcoes, ler_bytes};

/// Cabeçalho de um VFF (o mesmo que a OpenSKP confere). Sem número de versão: a OpenSKP trata como VFF.
const CABECALHO_VFF: [u8; 4] = [0xFF, 0xFE, 0xFF, 0x0E];

/// Posições de cada `assinatura` em `dados`, na ordem em que aparecem.
fn posicoes(dados: &[u8], assinatura: &[u8; 4]) -> Vec<usize> {
    (0..dados.len().saturating_sub(3))
        .filter(|&i| &dados[i..i + 4] == assinatura)
        .collect()
}

/// Um VFF cujo ZIP tem uma entrada por tamanho de `declarados`, e cada entrada declara esse tamanho
/// descomprimido (o conteúdo de verdade é `x`, uma letra).
fn vff_que_declara(declarados: &[u64]) -> Vec<u8> {
    let nomes: Vec<String> = (0..declarados.len())
        .map(|i| format!("entrada{i}.dat"))
        .collect();
    let entradas: Vec<(&str, &[u8])> = nomes
        .iter()
        .map(|nome| (nome.as_str(), &b"x"[..]))
        .collect();
    let mut zip = openskp::zip::write_zip(&entradas);
    let centrais = posicoes(&zip, b"PK\x01\x02");
    let locais = posicoes(&zip, b"PK\x03\x04");
    assert_eq!(centrais.len(), declarados.len());
    assert_eq!(locais.len(), declarados.len());
    for (i, &tamanho) in declarados.iter().enumerate() {
        let tamanho32 = u32::try_from(tamanho).expect("ZIP de 32 bits: cada entrada cabe em 4 GB");
        let bytes = tamanho32.to_le_bytes();
        zip[centrais[i] + 24..centrais[i] + 28].copy_from_slice(&bytes);
        zip[locais[i] + 22..locais[i] + 26].copy_from_slice(&bytes);
    }
    let mut arquivo = CABECALHO_VFF.to_vec();
    arquivo.extend_from_slice(&zip);
    arquivo
}

#[test]
fn bomba_de_2_gb_declarada_e_recusada_com_o_limite_padrao() {
    // 2.147.495.046 bytes declarados (2 GiB + 11.398) em duas entradas, num arquivo de poucos KB: passa
    // do limite padrão (2 GB) por 11 KB; a recusa tem de sair antes de qualquer descompressão.
    let bytes = vff_que_declara(&[2 * 1024 * 1024 * 1024, 11_398]);
    assert!(bytes.len() < 1024, "a bomba tem poucos bytes de verdade");
    let inicio = Instant::now();
    let erro = ler_bytes(bytes, &opcoes_padrao()).expect_err("deveria recusar");
    assert!(
        inicio.elapsed() < Duration::from_secs(1),
        "{:?}",
        inicio.elapsed()
    );
    assert_eq!(
        erro,
        Erro::LimiteExcedido {
            grandeza: Grandeza::BytesDescomprimidos,
            quantidade: 2_147_495_046,
            limite: 2 * 1024 * 1024 * 1024,
        }
    );
    assert!(
        erro.to_string().contains("ocuparia 2,0 GB na memória"),
        "{erro}"
    );
}

#[test]
fn declarado_de_1_gb_passa_da_conferencia_com_o_limite_de_2_gb() {
    // 1.073.753.222 bytes declarados: recusado antes (limite de 1 GB), agora passa da conferência de
    // bytes descomprimidos. Quem recusa é a OpenSKP (o ZIP não traz um modelo), como `ArquivoInvalido`,
    // O teste só confere o tempo da recusa, não a memória usada.
    let bytes = vff_que_declara(&[1_073_753_222]);
    let inicio = Instant::now();
    let erro = ler_bytes(bytes, &opcoes_padrao()).expect_err("não há modelo dentro do ZIP");
    assert!(
        inicio.elapsed() < Duration::from_secs(1),
        "{:?}",
        inicio.elapsed()
    );
    assert!(
        !matches!(
            erro,
            Erro::LimiteExcedido {
                grandeza: Grandeza::BytesDescomprimidos,
                ..
            }
        ),
        "{erro:?}"
    );
}

#[test]
fn recusa_acontece_antes_da_thread_de_leitura() {
    // O leitor injetado dá panic. Se a bomba chegasse à thread, o erro seria `FalhaInterna`.
    let bytes = vff_que_declara(&[10 * 1024 * 1024]);
    let opcoes = Opcoes {
        bytes_descomprimidos_maximos: 1024 * 1024,
        ..opcoes_padrao()
    };
    let erro = ler_bytes_com_leitor(bytes, &opcoes, leitor_com_panic("nao devia chegar"))
        .expect_err("deveria recusar");
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                grandeza: Grandeza::BytesDescomprimidos,
                quantidade,
                limite,
            } if quantidade == 10 * 1024 * 1024 && limite == 1024 * 1024
        ),
        "{erro:?}"
    );
}

#[test]
fn a_soma_das_entradas_conta_e_nao_so_a_maior() {
    // Cada entrada (600 KiB) está abaixo do limite (1 MiB); a soma (1,17 MiB) não.
    let bytes = vff_que_declara(&[600 * 1024, 600 * 1024]);
    let opcoes = Opcoes {
        bytes_descomprimidos_maximos: 1024 * 1024,
        ..opcoes_padrao()
    };
    let erro = ler_bytes(bytes, &opcoes).expect_err("deveria recusar pela soma");
    assert_eq!(
        erro,
        Erro::LimiteExcedido {
            grandeza: Grandeza::BytesDescomprimidos,
            quantidade: 2 * 600 * 1024,
            limite: 1024 * 1024,
        }
    );
}

#[test]
fn zip_dentro_do_limite_passa_da_conferencia() {
    // Com tamanhos pequenos, a conferência deixa passar: quem recusa agora é a OpenSKP (o ZIP não traz
    // um modelo), como ArquivoInvalido. O que não pode acontecer é a conferência de bytes recusar.
    let bytes = vff_que_declara(&[1000, 2000]);
    let erro = ler_bytes(bytes, &opcoes_padrao()).expect_err("não há modelo dentro do ZIP");
    assert!(
        !matches!(
            erro,
            Erro::LimiteExcedido {
                grandeza: Grandeza::BytesDescomprimidos,
                ..
            }
        ),
        "{erro:?}"
    );
}
