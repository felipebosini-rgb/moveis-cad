//! Limite de memória da leitura de FBX contra uma "bomba" de descompressão: um array de
//! 128 MiB de zeros comprimido em zlib, que cabe em poucos MB de arquivo. O teto de
//! memória do ufbx tem de recusar a leitura antes de alocar o array inteiro.
//!
//! Fica num arquivo de teste próprio (um processo só) para que a medida de memória do
//! processo (VmHWM, o pico de uso) não seja afetada por outros testes.

mod fbx_comum;
use fbx_comum::*;

use importador::cena::Limites;
use std::time::{Duration, Instant};

/// Tamanho da bomba: 5.592.405 vértices de 3 doubles (24 bytes cada), ou seja, cerca de
/// 128 MiB (o ufbx exige que o número de doubles seja múltiplo de 3).
const BYTES_DA_BOMBA: u64 = 24 * 5_592_405;

/// Um FBX binário com uma geometria de `bytes_descomprimidos` bytes de vértices (zeros,
/// comprimidos em zlib) e um triângulo de índices, ligada a um modelo na raiz.
fn fbx_com_array_comprimido(bytes_descomprimidos: u64) -> Vec<u8> {
    let geometria = NoBin::novo(
        "Geometry",
        vec![
            Valor::I64(100),
            Valor::Texto("Bomba\x00\x01Geometry"),
            Valor::Texto("Mesh"),
        ],
        vec![
            NoBin::novo(
                "Vertices",
                vec![Valor::ArrF64Zlib {
                    quantidade: (bytes_descomprimidos / 8) as u32,
                    zlib: zlib_de_zeros(bytes_descomprimidos),
                }],
                vec![],
            ),
            NoBin::novo(
                "PolygonVertexIndex",
                vec![Valor::ArrI32(vec![0, 1, -3])],
                vec![],
            ),
        ],
    );
    let modelo = NoBin::novo(
        "Model",
        vec![
            Valor::I64(200),
            Valor::Texto("Bomba\x00\x01Model"),
            Valor::Texto("Mesh"),
        ],
        vec![],
    );
    let conexoes = NoBin::novo(
        "Connections",
        vec![],
        vec![
            NoBin::novo(
                "C",
                vec![Valor::Texto("OO"), Valor::I64(100), Valor::I64(200)],
                vec![],
            ),
            NoBin::novo(
                "C",
                vec![Valor::Texto("OO"), Valor::I64(200), Valor::I64(0)],
                vec![],
            ),
        ],
    );
    let objetos = NoBin::novo("Objects", vec![], vec![geometria, modelo]);
    fbx_binario(&[objetos, conexoes])
}

/// O pico de memória do processo (VmHWM de `/proc/self/status`), em KB; `None` fora do
/// Linux.
fn pico_de_memoria_kb() -> Option<u64> {
    let texto = std::fs::read_to_string("/proc/self/status").ok()?;
    texto
        .lines()
        .find_map(|linha| linha.strip_prefix("VmHWM:"))
        .and_then(|valor| valor.split_whitespace().next()?.parse().ok())
}

/// Sanidade do codificador de teste: arrays comprimidos pequenos (com cópias de vários
/// comprimentos) têm de ser lidos sem erro, senão a bomba testaria outra coisa.
#[test]
fn array_comprimido_pequeno_e_lido_sem_erro() {
    for tamanho in [72u64, 1608, 8016] {
        let bytes = fbx_com_array_comprimido(tamanho);
        let cena = ler(&bytes).unwrap_or_else(|e| panic!("tamanho {tamanho}: {e}"));
        let triangulos: usize = cena.malhas.iter().map(|m| m.triangulos.len()).sum();
        assert_eq!(triangulos, 1, "tamanho {tamanho}");
    }
}

/// D1: um array de cerca de 128 MiB comprimido num arquivo de poucos KB é recusado com
/// `LimiteExcedido`, em pouco tempo, e o pico de memória do processo fica bem abaixo de
/// 128 MiB.
#[test]
fn bomba_de_descompressao_e_recusada_antes_de_alocar_o_array() {
    let bytes = fbx_com_array_comprimido(BYTES_DA_BOMBA);
    assert!(
        bytes.len() < 2 * 1024 * 1024,
        "a bomba precisa ser pequena: {} bytes",
        bytes.len()
    );
    let mut limites = Limites::default();
    limites.max_triangulos_lidos = 100_000;
    let opcoes = Opcoes {
        limites,
        ..Opcoes::default()
    };
    let inicio = Instant::now();
    let resultado = ler_com(&bytes, &opcoes);
    let decorrido = inicio.elapsed();
    assert!(
        matches!(resultado, Err(ErroFbx::LimiteExcedido { .. })),
        "a bomba devia ser recusada, veio: {resultado:?}"
    );
    assert!(
        decorrido < Duration::from_secs(10),
        "recusa lenta demais: {decorrido:?}"
    );
    if let Some(pico) = pico_de_memoria_kb() {
        assert!(
            pico < 96 * 1024,
            "o pico de memória do processo chegou a {pico} KB; o array de 128 MiB foi alocado"
        );
    }
}
