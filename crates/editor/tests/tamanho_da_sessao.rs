//! Teto do tamanho de `Sessao` na pilha. O passo "Testes com pilha reduzida" do CI roda os testes
//! com `RUST_MIN_STACK=524288` (pilha de 512 KiB). Cada passagem de `Sessao` por valor copia o
//! tamanho inteiro, então um estado grande guardado por valor dentro dela estoura essa pilha
//! (foi o caso do `peso_do_projeto`, aceite_4). Estado grande vai numa `Box`.

use editor::Sessao;

/// Teto em bytes para `size_of::<Sessao>()`, com folga de cerca de 10% sobre o valor atual (9456 com
/// `edicao_livre` numa `Box`; com o campo por valor a Sessao tinha 10928 bytes e passa deste teto).
const TETO_DO_TAMANHO_DA_SESSAO: usize = 10400;

#[test]
fn sessao_cabe_no_teto_da_pilha_reduzida_do_ci() {
    let tamanho = std::mem::size_of::<Sessao>();
    assert!(
        tamanho <= TETO_DO_TAMANHO_DA_SESSAO,
        "size_of::<Sessao>() = {tamanho} bytes, acima do teto de {TETO_DO_TAMANHO_DA_SESSAO}. \
         O CI roda com pilha de 512 KiB (RUST_MIN_STACK=524288) e cada passagem de Sessao por valor \
         copia o tamanho inteiro: guarde o estado grande dentro dela numa Box, como `edicao_livre`, \
         em vez de por valor."
    );
}
