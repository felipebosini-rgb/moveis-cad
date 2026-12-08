//! Cantos entre trechos (F2a): cada trecho sai do motor RETO, com a origem no canto
//! frontal-esquerdo do próprio trecho (X = 0, Y = 0, Z = 0; a frente em Y = 0, o corpo em
//! Y positivo, a altura em Z). Só no fim do cálculo a peça recebe a transformação do trecho,
//! que a leva ao lugar no móvel.
//!
//! **Quem é a origem.** O trecho que passa pelo canto é o "ancora": fica na origem, sem
//! transformação. Em L é o trecho que `passa` no único canto; em U é o do meio (o trecho 1),
//! que passa nos dois. Cada trecho que para é encostado na frente do ancora, com as costas na
//! parede do lado de `virada` (ver [`junta`]).
//!
//! A geometria está na especificação do F2a (`/mnt/project-files/editor-movel-f2a/`), com
//! exemplos numéricos de L e U que os testes conferem.

use modelo::{Receita, Transformacao};

/// Transformação de cada trecho da receita, na ordem dos trechos (ver
/// [`Receita::transformacao_do_trecho`]).
pub(crate) fn transformacoes(receita: &Receita) -> Vec<Transformacao> {
    (0..receita.trechos.len())
        .map(|i| receita.transformacao_do_trecho(i))
        .collect()
}

/// Aplica a transformação do trecho a uma transformação da peça (que está no sistema reto do
/// trecho). Trecho identidade não mexe na peça.
pub(crate) fn posicionar(do_trecho: &Transformacao, da_peca: &Transformacao) -> Transformacao {
    if *do_trecho == Transformacao::identidade() {
        *da_peca
    } else {
        do_trecho.compor(da_peca)
    }
}
