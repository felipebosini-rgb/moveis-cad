//! Esmaecer: quais objetos da cena recuam e saem misturados com o fundo. O desenho (o recuo, a mistura de 55 % e o
//! alfa 200 das arestas) está em `shader.wgsl`; aqui fica a lista que o desenho e as arestas usam.

use crate::cena::CenaVista;

/// Bit 31 da marca de um id: o objeto é esmaecido (os bits 1 a 30 são o grupo, o bit 0 a seleção).
pub(super) const BIT_ESMAECIDO: u32 = 1 << 31;

/// Os esmaecidos tratados, na ordem da cena: só os 16 primeiros COM malha (triângulos ou instância). Os demais saem
/// como objeto comum: sem recuo, sem mistura, sem alfa 200 e sem o bit 31.
pub(super) fn tratados(cena: &CenaVista) -> Vec<u32> {
    cena.objetos
        .iter()
        .filter(|o| o.esmaecido && (!o.malha.triangulos.is_empty() || o.instancia.is_some()))
        .take(16)
        .map(|o| o.id)
        .collect()
}

/// Os ids que recuam no uniforme (até 16; zero no resto). O id 0 é o fundo e nunca recua.
pub(super) fn ids_recuados(ids: &[u32]) -> [[u32; 4]; 4] {
    let mut r = [[0u32; 4]; 4];
    for (i, id) in ids.iter().take(16).enumerate() {
        r[i / 4][i % 4] = *id;
    }
    r
}
