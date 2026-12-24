//! Identificadores estáveis das entidades geradas: o `Id` de cada entidade da vista deriva do
//! `Id` do objeto do modelo, do tipo de vista e de um papel dentro do objeto. Regerar a vista
//! dá os mesmos `Id` (a seleção e a ligação não se perdem) e a vista nunca depende de sorteio.

use std::collections::HashSet;

use modelo::{Entidade2D, Id, Uuid};

/// Qual vista gerou a entidade (entra no cálculo do `Id`: o mesmo objeto na planta e na elevação
/// dá entidades de `Id` diferentes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TipoDeVista {
    Planta = 1,
    Elevacao = 2,
    Corte = 3,
    Detalhe = 4,
    Fachada = 5,
    Cobertura = 6,
    Situacao = 7,
    PlantaDeForro = 8,
    PaginacaoDePiso = 9,
    /// Detalhamento de marcenaria (D8, formato 26): um valor por conteúdo, para que cada vista
    /// tenha o próprio `Id`.
    MarcenariaExterna = 10,
    MarcenariaInterna = 11,
    MarcenariaCorte = 12,
    MarcenariaPecas = 13,
    MarcenariaFerragens = 14,
    MarcenariaFicha = 15,
}

pub(crate) struct Ids {
    vista: TipoDeVista,
    usados: HashSet<Uuid>,
}

/// Mistura de 64 bits (splitmix64): bom o bastante para espalhar bytes, sem dependência.
fn misturar(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `Uuid` derivado de `(vista, base, papel, indice, tentativa)`: duas passadas de FNV-1a de 64
/// bits (sementes diferentes) com a mistura final, formando os 128 bits; os bits de versão e
/// variante dizem "UUID versão 8" (definido pela aplicação).
fn derivar(vista: TipoDeVista, base: Uuid, papel: &str, indice: u32, tentativa: u32) -> Uuid {
    let mut entrada: Vec<u8> = Vec::with_capacity(40 + papel.len());
    entrada.push(vista as u8);
    entrada.extend_from_slice(base.as_bytes());
    entrada.extend_from_slice(papel.as_bytes());
    entrada.push(0);
    entrada.extend_from_slice(&indice.to_le_bytes());
    entrada.extend_from_slice(&tentativa.to_le_bytes());
    let fnv = |semente: u64| {
        let mut h = semente;
        for &b in &entrada {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        misturar(h)
    };
    let (a, b) = (fnv(0xCBF2_9CE4_8422_2325), fnv(0x84222325_CBF29CE4));
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0F) | 0x80;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    Uuid::from_bytes(bytes)
}

impl Ids {
    pub(crate) fn novo(vista: TipoDeVista) -> Self {
        Ids {
            vista,
            usados: HashSet::new(),
        }
    }

    /// O `Id` da entidade `papel` número `indice` do objeto `base`. Colisão (que não acontece na
    /// prática, 2^-122) é resolvida de forma determinística: tenta de novo com outra tentativa.
    pub(crate) fn id(&mut self, base: Uuid, papel: &str, indice: u32) -> Id<Entidade2D> {
        let mut tentativa = 0;
        loop {
            let u = derivar(self.vista, base, papel, indice, tentativa);
            if self.usados.insert(u) {
                return Id::de_uuid(u);
            }
            tentativa += 1;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mesmo_objeto_papel_e_indice_dao_o_mesmo_id_e_o_resto_muda() {
        let base = Uuid::from_u128(42);
        let a = Ids::novo(TipoDeVista::Planta).id(base, "contorno", 0);
        let b = Ids::novo(TipoDeVista::Planta).id(base, "contorno", 0);
        assert_eq!(a, b);
        let mut ids = Ids::novo(TipoDeVista::Planta);
        let todos = [
            ids.id(base, "contorno", 0),
            ids.id(base, "contorno", 1),
            ids.id(base, "hachura", 0),
            ids.id(Uuid::from_u128(43), "contorno", 0),
        ];
        for i in 0..todos.len() {
            for j in 0..i {
                assert_ne!(todos[i], todos[j]);
            }
        }
        assert_ne!(Ids::novo(TipoDeVista::Elevacao).id(base, "contorno", 0), a);
    }

    #[test]
    fn colisao_forcada_e_resolvida_sem_repetir() {
        let base = Uuid::from_u128(7);
        let mut ids = Ids::novo(TipoDeVista::Corte);
        let primeiro = ids.id(base, "x", 0);
        // Pedir o mesmo de novo no mesmo gerador dá outro (tentativa seguinte).
        let segundo = ids.id(base, "x", 0);
        assert_ne!(primeiro, segundo);
        // E é determinístico.
        let mut outro = Ids::novo(TipoDeVista::Corte);
        assert_eq!(outro.id(base, "x", 0), primeiro);
        assert_eq!(outro.id(base, "x", 0), segundo);
    }

    #[test]
    fn id_e_um_uuid_versao_8() {
        let u = Ids::novo(TipoDeVista::Detalhe)
            .id(Uuid::nil(), "a", 0)
            .uuid();
        assert_eq!(u.get_version_num(), 8);
    }
}
