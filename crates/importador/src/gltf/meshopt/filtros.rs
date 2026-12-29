//! Filtros do `EXT_meshopt_compression` (Apêndice B), aplicados depois do decodificador de
//! atributos, sobre os bytes do bufferView, em Rust puro.
//!
//! A conta segue a versão escalar do `meshoptimizer` (`vertexfilter.cpp`), em `f32`, com o
//! mesmo arredondamento (metade para longe de zero, pelo sinal do componente). A
//! especificação admite ±1 ULP; os testes comparam com o crate `meshopt` (dev-dependency) com
//! tolerância de 1 unidade no inteiro.
//!
//! Quem chama confere a combinação filtro/`byteStride` antes (ver `conferir_modo` em
//! `super`): aqui cada função assume o tamanho certo e não faz checagens de forma.

/// Filtro octaédrico de vetores unitários com componentes de 8 bits (`byteStride` 4).
pub(super) fn octaedrico_8(bytes: &mut [u8]) {
    for quadro in bytes.as_chunks_mut::<4>().0 {
        let entrada = [0, 1, 2].map(|k| f32::from(quadro[k] as i8));
        let saida = octaedrico(entrada, 127.0);
        for (k, v) in saida.into_iter().enumerate() {
            quadro[k] = (v as i8) as u8;
        }
    }
}

/// Filtro octaédrico com componentes de 16 bits (`byteStride` 8). O quarto componente
/// (dado extra, como a tangente) passa sem filtro.
pub(super) fn octaedrico_16(bytes: &mut [u8]) {
    for quadro in bytes.as_chunks_mut::<8>().0 {
        let entrada = [0, 1, 2].map(|k| f32::from(i16_de(quadro, k)));
        let saida = octaedrico(entrada, 32767.0);
        for (k, v) in saida.into_iter().enumerate() {
            quadro[2 * k..2 * k + 2].copy_from_slice(&(v as i16).to_le_bytes());
        }
    }
}

/// Conta do filtro octaédrico: `x`, `y` e `z` (com `z` = 1.0 codificado) vão a um vetor
/// unitário com componentes escalados por `maximo`.
fn octaedrico(entrada: [f32; 3], maximo: f32) -> [i32; 3] {
    let [x0, y0, z0] = entrada;
    let mut x = x0;
    let mut y = y0;
    let z = z0 - x.abs() - y.abs();
    // Ajuste das coordenadas do hemisfério negativo.
    let t = if z >= 0.0 { 0.0 } else { z };
    x += if x >= 0.0 { t } else { -t };
    y += if y >= 0.0 { t } else { -t };
    let comprimento = (x * x + y * y + z * z).sqrt();
    let escala = maximo / comprimento;
    [
        arredonda(x, escala),
        arredonda(y, escala),
        arredonda(z, escala),
    ]
}

/// Filtro de quatérnios: três componentes de 16 bits (escalados por √2) e, no último, o
/// índice do maior componente (2 bits) junto com o `1.0` codificado.
pub(super) fn quaternio(bytes: &mut [u8]) {
    let escala = 32767.0f32 / 2.0f32.sqrt();
    for quadro in bytes.as_chunks_mut::<8>().0 {
        let q = [0, 1, 2, 3].map(|k| i32::from(i16_de(quadro, k)));
        let s = (q[3] | 3) as f32;
        let x = q[0] as f32;
        let y = q[1] as f32;
        let z = q[2] as f32;
        let ws = s * s;
        let ww = ws * 2.0 - x * x - y * y - z * z;
        let w = (if ww >= 0.0 { ww } else { 0.0 }).sqrt();
        let ss = escala / s;
        let xf = arredonda(x, ss);
        let yf = arredonda(y, ss);
        let zf = arredonda(z, ss);
        let wf = arredonda(w, ss);
        let qc = (q[3] & 3) as usize;
        let mut saida = [0i16; 4];
        saida[(qc + 1) & 3] = xf as i16;
        saida[(qc + 2) & 3] = yf as i16;
        saida[(qc + 3) & 3] = zf as i16;
        saida[qc] = wf as i16;
        for (k, v) in saida.iter().enumerate() {
            quadro[2 * k..2 * k + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
}

/// Filtro exponencial: cada palavra de 32 bits é `2^e × m`, com `e` nos 8 bits altos (com
/// sinal) e `m` nos 24 baixos (com sinal). Cada palavra é decodificada sozinha, então o
/// `byteStride` (múltiplo de 4) não muda o resultado.
pub(super) fn exponencial(bytes: &mut [u8]) {
    for palavra in bytes.as_chunks_mut::<4>().0 {
        let v = u32::from_le_bytes([palavra[0], palavra[1], palavra[2], palavra[3]]);
        let m = ((v << 8) as i32) >> 8;
        let e = (v as i32) >> 24;
        // 2^e por montagem direta do expoente (e + 127 nos bits 23..30).
        let potencia = f32::from_bits(((e + 127) as u32) << 23);
        let valor = potencia * (m as f32);
        palavra.copy_from_slice(&valor.to_bits().to_le_bytes());
    }
}

/// Lê o componente `k` (16 bits com sinal, little-endian) de um quadro de 8 bytes.
fn i16_de(quadro: &[u8], k: usize) -> i16 {
    i16::from_le_bytes([quadro[2 * k], quadro[2 * k + 1]])
}

/// Arredondamento do C (`int(v * escala ± 0,5)`): metade para longe de zero, pelo sinal de
/// `v`, e truncamento para inteiro.
fn arredonda(v: f32, escala: f32) -> i32 {
    let meio = if v >= 0.0 { 0.5 } else { -0.5 };
    (v * escala + meio) as i32
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn exponencial_de_zero_e_um() {
        // e = 0, m = 1: 2^0 × 1 = 1.0.
        let mut bytes = 1u32.to_le_bytes().to_vec();
        exponencial(&mut bytes);
        assert_eq!(f32::from_le_bytes(bytes.try_into().unwrap()), 1.0);
    }

    #[test]
    fn exponencial_com_expoente_negativo_e_mantissa_negativa() {
        // e = -3 (0xfd), m = -5: -5 / 8 = -0.625.
        let v = (0xfdu32 << 24) | (((-5i32) as u32) & 0x00ff_ffff);
        let mut bytes = v.to_le_bytes().to_vec();
        exponencial(&mut bytes);
        assert_eq!(f32::from_le_bytes(bytes.try_into().unwrap()), -0.625);
    }

    #[test]
    fn octaedrico_do_eixo_z_positivo() {
        // (0, 0, 1) codificado com K = 8: z = 127, x = y = 0 → (0, 0, 127).
        let mut bytes = vec![0u8, 0, 127, 9];
        octaedrico_8(&mut bytes);
        assert_eq!(&bytes, &[0, 0, 127, 9]);
    }
}
