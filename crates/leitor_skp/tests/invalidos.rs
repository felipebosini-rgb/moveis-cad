//! Bytes que não são um .skp que a OpenSKP abra: vazios, lixo, cabeçalho certo com o resto cortado.
//! Nada disso pode dar panic nem derrubar o processo; cada caso volta como `ArquivoInvalido`.

mod comum;

use comum::{gerar_skp, opcoes_padrao};
use leitor_skp::{Erro, ler_bytes};

fn invalido(bytes: Vec<u8>) -> Erro {
    ler_bytes(bytes, &opcoes_padrao()).expect_err("deveria recusar")
}

#[test]
fn bytes_vazios_sao_recusados_antes_da_thread() {
    let erro = invalido(Vec::new());
    assert!(matches!(erro, Erro::ArquivoInvalido { .. }), "{erro:?}");
    assert!(
        erro.detalhe_tecnico().is_some(),
        "o detalhe técnico fica para o log"
    );
}

#[test]
fn lixo_sem_cabecalho_e_recusado() {
    let lixo: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    let erro = invalido(lixo);
    assert!(matches!(erro, Erro::ArquivoInvalido { .. }), "{erro:?}");
}

#[test]
fn cabecalho_certo_com_o_resto_cortado_e_recusado() {
    let inteiro = gerar_skp();
    let erro = invalido(inteiro[..100].to_vec());
    assert!(matches!(erro, Erro::ArquivoInvalido { .. }), "{erro:?}");
}

#[test]
fn mensagem_para_o_usuario_nao_tem_termos_internos() {
    let erro = invalido(Vec::new());
    let texto = erro.to_string();
    // `.glb` aparece de propósito: é o formato que o usuário pode exportar, não um termo interno.
    for proibido in ["openskp", "panic", "stage", "legacy", "parse", "gltf"] {
        assert!(
            !texto.to_lowercase().contains(&proibido.to_lowercase()),
            "{texto}"
        );
    }
    assert!(texto.contains(".skp"), "{texto}");
}
