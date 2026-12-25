//! Os dois limites andam juntos: o leitor de .skp aceita até o tamanho que o `.axarq` guarda por
//! recurso. O .skp original é gravado dentro do projeto quando a limpeza muda o visual; acima do
//! limite do `.axarq`, a importação falharia só na confirmação, depois de lido e medido.
//!
//! O .glb limpo, gravado junto no projeto, passa pelo mesmo teto do `.axarq` e não é coberto
//! por este teste (nos três arquivos reais ele ficou entre 72 e 102 MB).

#![cfg(feature = "skp")]

#[test]
fn skp_que_o_leitor_aceita_cabe_no_projeto() {
    let do_leitor = leitor_skp::Opcoes::default().tamanho_maximo_arquivo;
    let do_projeto = arquivo::Limites::default().max_entrada;
    assert!(
        do_leitor <= do_projeto,
        "o leitor de .skp aceita {do_leitor} bytes, mas o .axarq guarda no máximo {do_projeto} por recurso: quem subir um sobe o outro"
    );
}
