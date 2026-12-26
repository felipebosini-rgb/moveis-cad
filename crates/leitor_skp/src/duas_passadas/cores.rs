//! Cores padrão do modelo e cor por etiqueta. A OpenSKP acha as duas varrendo os bytes do `model.dat`
//! inteiro. A leitura em peças faz a mesma conta sobre o modelo original; se der diferente do que o enxuto
//! deu, a reserva. Segue a OpenSKP (licença MIT): o mesmo padrão de bytes e a mesma ordem de busca.

use openskp::model::Color3;

use super::Reserva;

const FACE_FRONT_TAG: [u8; 6] = [0x5C, 0x73, 0x04, 0x00, 0x00, 0x00];
const FACE_BACK_TAG: [u8; 6] = [0x5D, 0x73, 0x04, 0x00, 0x00, 0x00];

/// Cores padrão de frente e de verso: a primeira ocorrência do par de etiquetas no modelo.
pub(super) fn face_colors(model_dat: &[u8]) -> Option<(Color3, Color3)> {
    let len = model_dat.len();
    let mut at = 0;
    while at + 20 <= len {
        if model_dat[at..at + 6] == FACE_FRONT_TAG && model_dat[at + 10..at + 16] == FACE_BACK_TAG {
            return Some((
                [model_dat[at + 6], model_dat[at + 7], model_dat[at + 8]],
                [model_dat[at + 16], model_dat[at + 17], model_dat[at + 18]],
            ));
        }
        at += 1;
    }
    None
}

/// Cor por etiqueta: o valor do registro `7347` dentro do bloco `FB 01`, quando ele existe.
pub(super) fn color_by_tag(model_dat: &[u8]) -> bool {
    let len = model_dat.len();
    let mut at = 0;
    while at + 12 <= len {
        if model_dat[at] == 0xFB
            && model_dat[at + 1] == 0x01
            && model_dat[at + 6] == 0x3C
            && model_dat[at + 7] == 0x73
        {
            let outer_len = u32::from_le_bytes([
                model_dat[at + 2],
                model_dat[at + 3],
                model_dat[at + 4],
                model_dat[at + 5],
            ]) as usize;
            let inner_len = u32::from_le_bytes([
                model_dat[at + 8],
                model_dat[at + 9],
                model_dat[at + 10],
                model_dat[at + 11],
            ]) as usize;
            if outer_len >= 6 && outer_len - 6 == inner_len && inner_len <= len - (at + 12) {
                let mut p = at + 12;
                let end = p + inner_len;
                while p + 6 <= end {
                    let tag = u16::from_le_bytes([model_dat[p], model_dat[p + 1]]);
                    let sz = u32::from_le_bytes([
                        model_dat[p + 2],
                        model_dat[p + 3],
                        model_dat[p + 4],
                        model_dat[p + 5],
                    ]) as usize;
                    p += 6;
                    if sz > end - p {
                        break;
                    }
                    if tag == 0x7347 && sz == 1 && model_dat[p] <= 1 {
                        return model_dat[p] == 1;
                    }
                    p += sz;
                }
            }
        }
        at += 1;
    }
    false
}

/// Confere, sobre o modelo original, as cores que o enxuto deu (`face_colors` e `color_by_tag` do
/// `full_parse` do enxuto). Diferente → reserva.
pub(super) fn conferir(
    modelo_original: &[u8],
    achado_no_enxuto: (Option<(Color3, Color3)>, bool),
) -> Result<(), Reserva> {
    let do_original = (face_colors(modelo_original), color_by_tag(modelo_original));
    if do_original == achado_no_enxuto {
        Ok(())
    } else {
        Err(Reserva("cores padrão diferentes"))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cor_de_frente_e_de_verso() -> Vec<u8> {
        let mut v = FACE_FRONT_TAG.to_vec();
        v.extend_from_slice(&[10, 20, 30]);
        v.push(0);
        v.extend_from_slice(&FACE_BACK_TAG);
        v.extend_from_slice(&[40, 50, 60]);
        v.push(0);
        v
    }

    #[test]
    fn face_colors_vazio_e_padrao_cortado_nao_acham_nada() {
        assert_eq!(face_colors(&[]), None);
        let inteiro = cor_de_frente_e_de_verso();
        assert_eq!(inteiro.len(), 20);
        assert_eq!(face_colors(&inteiro), Some(([10, 20, 30], [40, 50, 60])));
        assert_eq!(face_colors(&inteiro[..19]), None);
    }

    #[test]
    fn color_by_tag_le_o_registro_7347() {
        // FB 01, tamanho externo 13, 3C 73, tamanho interno 7, depois o registro 7347 com valor 1.
        let mut ligada = vec![0xFB, 0x01];
        ligada.extend_from_slice(&13u32.to_le_bytes());
        ligada.extend_from_slice(&[0x3C, 0x73]);
        ligada.extend_from_slice(&7u32.to_le_bytes());
        ligada.extend_from_slice(&[0x47, 0x73]);
        ligada.extend_from_slice(&1u32.to_le_bytes());
        ligada.push(1);
        assert_eq!(ligada.len(), 19);
        assert!(color_by_tag(&ligada));

        let mut desligada = ligada.clone();
        *desligada.last_mut().expect("último byte") = 0;
        assert!(!color_by_tag(&desligada));

        // Cortado antes do fim do registro: não lê, não dá erro.
        assert!(!color_by_tag(&ligada[..18]));
        assert!(!color_by_tag(&[]));
    }

    #[test]
    fn cores_diferentes_do_enxuto_pedem_reserva() {
        let original = cor_de_frente_e_de_verso();
        assert!(conferir(&original, (face_colors(&original), false)).is_ok());
        assert!(matches!(
            conferir(&original, (None, false)),
            Err(Reserva("cores padrão diferentes"))
        ));
    }
}
