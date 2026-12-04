//! Separação de uma malha em corpos soltos.

use super::{Tolerancias, Triangulo};

/// Separa triângulos (já no espaço de destino, em milímetros) em corpos soltos.
///
/// Devolve, por corpo, os índices dos triângulos em ordem crescente; os corpos vêm
/// ordenados pelo menor índice. Triângulos degenerados não aparecem em corpo nenhum.
///
/// Esqueleto provisório: devolve a malha inteira como um corpo só.
pub fn separar_corpos(triangulos: &[Triangulo], _tolerancias: &Tolerancias) -> Vec<Vec<usize>> {
    if triangulos.is_empty() {
        return Vec::new();
    }
    vec![(0..triangulos.len()).collect()]
}
