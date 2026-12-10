//! GlobalId do IFC: o que vira o Id do objeto nativo.
//!
//! A função é cópia da `ifc::bytes_do_guid` (o pacote `ifc` não entra como dependência normal
//! só por isso). O teste `igual_ao_exportador` prova que dá o mesmo resultado em vários GUIDs,
//! inclusive inválidos.

use modelo::{Id, Uuid};

/// Alfabeto do GlobalId do IFC (64 caracteres, na ordem do valor).
const ALFABETO_GUID: &[u8; 64] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// Desfaz o GlobalId para os 16 bytes do UUID. `None` se o texto não tem 22 caracteres do
/// alfabeto, ou se o primeiro passa de `3` (o valor cabe em 128 bits só assim).
pub(crate) fn bytes_do_guid(guid: &str) -> Option<[u8; 16]> {
    if guid.len() != 22 {
        return None;
    }
    let mut n: u128 = 0;
    for (i, c) in guid.bytes().enumerate() {
        let v = ALFABETO_GUID.iter().position(|&a| a == c)? as u128;
        if i == 0 && v > 3 {
            return None;
        }
        n = (n << 6) | v;
    }
    Some(n.to_be_bytes())
}

/// O Id do objeto a partir do GlobalId: `Id::de_uuid` dos bytes do GUID quando ele é válido, para
/// que um IFC do nosso exportador volte com os mesmos Ids e um IFC de outro programa tenha Ids
/// estáveis entre importações. `None` se o GUID não é válido.
pub(crate) fn id_do_guid<T>(guid: &str) -> Option<Id<T>> {
    bytes_do_guid(guid).map(|b| Id::de_uuid(Uuid::from_bytes(b)))
}

/// Id determinístico para um objeto sem GlobalId utilizável: o mesmo arquivo dá sempre o mesmo
/// Id (a conversão com e sem geometria, e rodada duas vezes, tem de dar o mesmo resultado). Não é
/// criptográfico: duas passadas de FNV-1a sobre a chave, que é única por tipo e por registro.
pub(crate) fn id_deterministico<T>(chave: &str) -> Id<T> {
    let mut a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut b: u64 = 0x8422_2325_cbf2_9ce4;
    for byte in chave.bytes() {
        a ^= u64::from(byte);
        a = a.wrapping_mul(0x0000_0100_0000_01b3);
        b ^= u64::from(byte).rotate_left(17);
        b = b.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_be_bytes());
    bytes[8..].copy_from_slice(&b.to_be_bytes());
    Id::de_uuid(Uuid::from_bytes(bytes))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn igual_ao_exportador() {
        let validos = [
            "0YvctVUKr0kugbFTf53O9L",
            "1uvZtXNMH1pOIkI7U4_LGR",
            "3ZZZZZZZZZZZZZZZZZZZZZ",
            "0000000000000000000000",
            "2$$$$$$$$$$$$$$$$$$$$$",
        ];
        for guid in validos {
            assert_eq!(bytes_do_guid(guid), ifc::bytes_do_guid(guid), "{guid}");
            assert!(bytes_do_guid(guid).is_some(), "{guid}");
        }
        let invalidos = [
            "",
            "curto",
            "0YvctVUKr0kugbFTf53O9LX",
            "4ZZZZZZZZZZZZZZZZZZZZZ",
            "0YvctVUKr0kugbFTf53O9!",
            "0YvctVUKr0kugbFTf53O 9",
            "ééééééééééééééééééééé",
            "$$$$$$$$$$$$$$$$$$$$$$",
        ];
        for guid in invalidos {
            assert_eq!(bytes_do_guid(guid), ifc::bytes_do_guid(guid), "{guid}");
            assert!(bytes_do_guid(guid).is_none(), "{guid}");
        }
    }

    #[test]
    fn guid_do_exportador_volta_ao_uuid_original() {
        let uuid = Uuid::from_u128(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);
        let guid = ifc::guid_ifc(*uuid.as_bytes());
        let id: Id<modelo::Parede> = id_do_guid(&guid).expect("GUID válido");
        assert_eq!(id.uuid(), uuid);
    }
}
