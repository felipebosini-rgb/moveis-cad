//! CRC-32 (o mesmo do ZIP, do PNG e do `zlib.crc32`: polinômio 0xEDB88320 refletido), usado
//! como soma de verificação das linhas do arquivo de recuperação. Não é proteção contra
//! adulteração, só contra linha estragada (gravação cortada, disco, sincronização de nuvem).

/// Tabela de 256 entradas, calculada na compilação.
const TABELA: [u32; 256] = {
    let mut tabela = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        tabela[i] = c;
        i += 1;
    }
    tabela
};

/// CRC-32 dos bytes.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in bytes {
        c = TABELA[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

#[cfg(test)]
mod testes {
    use super::crc32;

    #[test]
    fn vetores_conhecidos() {
        // "check" do CRC-32/ISO-HDLC, conferido também com `zlib.crc32` do Python.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
    }

    #[test]
    fn um_bit_trocado_muda_a_soma() {
        let base = b"{\"seq\":1}".to_vec();
        let soma = crc32(&base);
        for i in 0..base.len() {
            for bit in 0..8 {
                let mut v = base.clone();
                v[i] ^= 1 << bit;
                assert_ne!(crc32(&v), soma);
            }
        }
    }
}
