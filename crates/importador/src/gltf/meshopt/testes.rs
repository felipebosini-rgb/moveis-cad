//! Testes do decodificador do `EXT_meshopt_compression` (dentro do crate, para ver os bytes
//! descomprimidos). O crate `meshopt` (dev-dependency) é o codificador de referência e o
//! decodificador do C++, para a comparação: o que ele decodifica, este decodifica igual; o que
//! ele recusa, este recusa, sem pânico.

use super::codec;
use super::filtros;
use meshopt::{
    EncodeExpMode, decode_filter_exp, decode_filter_oct, decode_filter_quat, decode_index_buffer,
    decode_index_sequence, decode_vertex_buffer, encode_filter_exp, encode_filter_oct,
    encode_filter_quat, encode_index_buffer, encode_index_sequence, encode_vertex_buffer_level,
};

/// Gerador pseudoaleatório determinístico (xorshift), sem dependência nova.
struct Gerador(u64);

impl Gerador {
    fn proximo(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn ate(&mut self, n: u64) -> u64 {
        self.proximo() % n
    }

    fn byte(&mut self) -> u8 {
        self.proximo() as u8
    }
}

/// Um elemento de `N` bytes, só para o decodificador do crate (que pede `T: Default`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Elemento<const N: usize>([u8; N]);

impl<const N: usize> Default for Elemento<N> {
    fn default() -> Self {
        Self([0; N])
    }
}

/// Vértices com padrões que exercitam os três modos de grupo (zero, 2 bits, 4 bits, 8 bits) e
/// os sentinelas: rampas suaves, pequenos ruídos e saltos ocasionais de valor.
fn vertices<const N: usize>(n: usize, g: &mut Gerador) -> Vec<Elemento<N>> {
    let mut saida = Vec::with_capacity(n);
    for i in 0..n {
        let mut e = [0u8; N];
        for (c, byte) in e.iter_mut().enumerate() {
            *byte = match g.ate(20) {
                0 => g.byte(),
                1..=4 => ((i * (c + 1)) as u8).wrapping_add(g.ate(4) as u8),
                _ => ((i * (c + 1)) as u8).wrapping_add(c as u8),
            };
        }
        saida.push(Elemento(e));
    }
    saida
}

fn bytes_de<const N: usize>(v: &[Elemento<N>]) -> Vec<u8> {
    v.iter().flat_map(|e| e.0).collect()
}

/// Decodificação do crate (a referência) dos atributos; `None` se o crate recusa.
fn referencia_atributos<const N: usize>(comp: &[u8], n: usize) -> Option<Vec<u8>> {
    decode_vertex_buffer::<Elemento<N>>(comp, n)
        .ok()
        .map(|v| bytes_de(&v))
}

/// Decodificação nossa dos atributos; `None` se recusa.
fn nosso_atributos(comp: &[u8], n: usize, passo: usize) -> Option<Vec<u8>> {
    let mut saida = Vec::new();
    codec::decodificar_atributos(comp, n, passo, &mut saida)
        .ok()
        .map(|()| saida)
}

fn confere_atributos<const N: usize>(n: usize, g: &mut Gerador) {
    let original = vertices::<N>(n, g);
    let comp = encode_vertex_buffer_level(&original, 2, Some(0)).unwrap();
    assert_eq!(comp[0], 0xa0, "o crate deve gerar a versão 0");
    let referencia =
        referencia_atributos::<N>(&comp, n).expect("o crate decodifica o que ele mesmo gera");
    assert_eq!(
        referencia,
        bytes_de(&original),
        "ida e volta do crate (N={N}, n={n})"
    );
    let nosso = nosso_atributos(&comp, n, N).expect("o nosso decodifica o que o crate gera");
    assert_eq!(nosso, referencia, "atributos N={N}, n={n}");
}

#[test]
fn atributos_v0_iguais_ao_crate_em_varios_passos_e_contagens() {
    let mut g = Gerador(0x9e37_79b9_7f4a_7c15);
    for n in [1, 2, 15, 16, 17, 31, 100, 255, 256, 257, 1000] {
        confere_atributos::<4>(n, &mut g);
        confere_atributos::<8>(n, &mut g);
        confere_atributos::<12>(n, &mut g);
    }
    for n in [1, 16, 33, 300] {
        confere_atributos::<20>(n, &mut g);
        confere_atributos::<36>(n, &mut g);
        confere_atributos::<64>(n, &mut g);
        confere_atributos::<128>(n, &mut g);
        confere_atributos::<256>(n, &mut g);
    }
}

#[test]
fn atributos_com_varios_blocos_respeitam_o_tamanho_do_bloco() {
    // Com N = 256 o bloco tem 32 elementos: 100 vértices são 4 blocos (32, 32, 32, 4).
    let mut g = Gerador(42);
    confere_atributos::<256>(100, &mut g);
    confere_atributos::<4>(600, &mut g);
}

/// Recusa de um cabeçalho que não é o da EXT: a versão 1 (`0xa1`) é recusada mesmo que o
/// crate a decodifique.
#[test]
fn atributos_versao_1_e_recusada() {
    let mut g = Gerador(7);
    let original = vertices::<8>(50, &mut g);
    let mut comp = encode_vertex_buffer_level(&original, 2, Some(1)).unwrap();
    assert_eq!(comp[0], 0xa1);
    assert!(nosso_atributos(&comp, 50, 8).is_none());
    comp[0] = 0xa0;
    assert!(
        nosso_atributos(&comp, 50, 8).is_none(),
        "0xa0 com corpo de v1 não decodifica"
    );
}

/// Índices de triângulos (cabeçalho `0xe1`): o crate gera, e o nosso tem que igualar.
fn confere_triangulos(indices: &[u32], vertices_n: usize) {
    let comp = encode_index_buffer(indices, vertices_n).unwrap();
    assert_eq!(comp[0], 0xe1);
    let mut saida = Vec::new();
    codec::decodificar_triangulos(&comp, indices.len(), 4, &mut saida).unwrap();
    let nosso: Vec<u32> = saida
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    // O codificador pode girar os triângulos; a referência é o decodificador do crate.
    let referencia = decode_index_buffer::<u32>(&comp, indices.len()).unwrap();
    assert_eq!(nosso, referencia, "triângulos u32 iguais ao crate");

    let comp16 = encode_index_buffer(indices, vertices_n).unwrap();
    let mut saida16 = Vec::new();
    codec::decodificar_triangulos(&comp16, indices.len(), 2, &mut saida16).unwrap();
    let nosso16: Vec<u16> = saida16
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    assert_eq!(
        nosso16,
        decode_index_buffer::<u16>(&comp16, indices.len()).unwrap()
    );
}

#[test]
fn triangulos_iguais_ao_crate() {
    // Grade (vizinhança boa: quase tudo cabe em um byte por triângulo).
    let mut grade = Vec::new();
    for j in 0..30u32 {
        for i in 0..30u32 {
            let a = j * 31 + i;
            grade.extend_from_slice(&[a, a + 1, a + 31, a + 1, a + 32, a + 31]);
        }
    }
    confere_triangulos(&grade, 31 * 31 + 1);

    // Aleatórios: força os códigos explícitos (0xfe/0xff e os índices com `decodeIndex`).
    let mut g = Gerador(99);
    let mut aleatorios = Vec::new();
    for _ in 0..3000 {
        for _ in 0..3 {
            aleatorios.push(g.ate(5000) as u32);
        }
    }
    confere_triangulos(&aleatorios, 5000);
}

#[test]
fn sequencia_igual_ao_crate() {
    let mut g = Gerador(5);
    let mut sequencia: Vec<u32> = (0..2000).collect();
    // Dois fluxos intercalados (duas linhas de base) e saltos.
    for i in (1..sequencia.len()).step_by(2) {
        sequencia[i] = 4000 - sequencia[i] + g.ate(3) as u32;
    }
    for _ in 0..50 {
        let k = g.ate(sequencia.len() as u64) as usize;
        sequencia[k] = g.ate(10_000) as u32;
    }
    let comp = encode_index_sequence(&sequencia, 10_000).unwrap();
    assert_eq!(comp[0], 0xd1);
    let mut saida = Vec::new();
    codec::decodificar_sequencia(&comp, sequencia.len(), 4, &mut saida).unwrap();
    let nosso: Vec<u32> = saida
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(nosso, sequencia);
    assert_eq!(
        nosso,
        decode_index_sequence::<u32>(&comp, sequencia.len()).unwrap()
    );
}

/// Fuzz diferencial: variações de um fluxo válido (bytes trocados, cortados ou acrescidos).
/// Onde o crate decodifica, o nosso tem que devolver os mesmos bytes; onde o crate recusa, o
/// nosso tem que recusar. Nada pode entrar em pânico.
#[test]
fn fuzz_atributos_e_triangulos_contra_o_crate() {
    let mut g = Gerador(0xdead_beef);
    let mut aceitos = 0usize;
    let mut recusados = 0usize;
    for rodada in 0..3000 {
        let n = 1 + g.ate(80) as usize;
        let comp = if rodada % 2 == 0 {
            let v = vertices::<8>(n, &mut g);
            encode_vertex_buffer_level(&v, 2, Some(0)).unwrap()
        } else {
            let tri: Vec<u32> = (0..3 * n).map(|_| g.ate(64) as u32).collect();
            encode_index_buffer(&tri, 64).unwrap()
        };
        let mut mutado = comp.clone();
        for _ in 0..(1 + g.ate(4)) {
            match g.ate(4) {
                0 if mutado.len() > 1 => {
                    let k = 1 + g.ate(mutado.len() as u64 - 1) as usize;
                    mutado[k] = g.byte();
                }
                1 if mutado.len() > 40 => {
                    let novo = mutado.len() - 1 - g.ate(20) as usize;
                    mutado.truncate(novo);
                }
                2 => mutado.push(g.byte()),
                _ => {}
            }
        }
        if rodada % 2 == 0 {
            let nosso = nosso_atributos(&mutado, n, 8);
            let crate_ok = decode_vertex_buffer::<Elemento<8>>(&mutado, n).ok();
            match (nosso, crate_ok) {
                (Some(a), Some(b)) => {
                    assert_eq!(a, bytes_de(&b), "rodada {rodada}: mesmos bytes");
                    aceitos += 1;
                }
                (None, None) => recusados += 1,
                (nosso, crate_ok) => panic!(
                    "rodada {rodada}: nosso {:?} e crate {:?} divergem",
                    nosso.map(|v| v.len()),
                    crate_ok.map(|v| v.len())
                ),
            }
        } else {
            let mut saida = Vec::new();
            let nosso = codec::decodificar_triangulos(&mutado, 3 * n, 4, &mut saida);
            let crate_ok = decode_index_buffer::<u32>(&mutado, 3 * n).ok();
            match (nosso.is_ok(), crate_ok) {
                (true, Some(b)) => {
                    let b: Vec<u8> = b.iter().flat_map(|x| x.to_le_bytes()).collect();
                    assert_eq!(saida, b, "rodada {rodada}: mesmos bytes (triângulos)");
                    aceitos += 1;
                }
                (false, None) => recusados += 1,
                (ok, r) => panic!(
                    "rodada {rodada}: nosso ok={ok} e crate ok={} divergem",
                    r.is_some()
                ),
            }
        }
    }
    assert!(
        aceitos > 100 && recusados > 100,
        "aceitos {aceitos}, recusados {recusados}"
    );
}

#[test]
fn cabecalho_errado_e_recusado_sem_pânico() {
    let mut saida = Vec::new();
    assert!(codec::decodificar_atributos(&[], 4, 4, &mut saida).is_err());
    assert!(codec::decodificar_triangulos(&[0xe0; 40], 3, 4, &mut saida).is_err());
    assert!(codec::decodificar_sequencia(&[0xd0; 40], 3, 4, &mut saida).is_err());
    assert!(codec::decodificar_atributos(&[0xa0], 4, 4, &mut saida).is_err());
}

#[test]
fn filtro_oct_de_8_bits_igual_ao_crate_com_tolerancia_de_um() {
    let mut g = Gerador(3);
    let normais: Vec<[f32; 4]> = (0..500)
        .map(|_| {
            let x = (g.ate(2001) as f32 / 1000.0) - 1.0;
            let y = (g.ate(2001) as f32 / 1000.0) - 1.0;
            let z = if g.ate(2) == 0 { 1.0 } else { -1.0 };
            let n = (x * x + y * y + z * z).sqrt().max(1e-6);
            [x / n, y / n, z / n, 0.25]
        })
        .collect();
    let codificadas = encode_filter_oct::<i8>(&normais, 8);
    let mut bytes: Vec<u8> = codificadas.iter().flatten().map(|v| *v as u8).collect();
    let mut referencia = codificadas.clone();
    decode_filter_oct(&mut referencia);
    filtros::octaedrico_8(&mut bytes);
    for (i, quadro) in referencia.iter().enumerate() {
        for k in 0..4 {
            let nosso = bytes[4 * i + k] as i8;
            let crate_v = quadro[k];
            assert!(
                (i32::from(nosso) - i32::from(crate_v)).abs() <= 1,
                "elemento {i} componente {k}: nosso {nosso} crate {crate_v}"
            );
        }
    }
}

#[test]
fn filtro_oct_de_16_bits_igual_ao_crate_com_tolerancia_de_um() {
    let mut g = Gerador(11);
    let normais: Vec<[f32; 4]> = (0..500)
        .map(|_| {
            let x = (g.ate(2001) as f32 / 1000.0) - 1.0;
            let y = (g.ate(2001) as f32 / 1000.0) - 1.0;
            let z = if g.ate(2) == 0 { 1.0 } else { -1.0 };
            let n = (x * x + y * y + z * z).sqrt().max(1e-6);
            [x / n, y / n, z / n, 3.0]
        })
        .collect();
    let codificadas = encode_filter_oct::<i16>(&normais, 16);
    let mut bytes: Vec<u8> = codificadas
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut referencia = codificadas.clone();
    decode_filter_oct(&mut referencia);
    filtros::octaedrico_16(&mut bytes);
    for (i, quadro) in referencia.iter().enumerate() {
        for k in 0..4 {
            let nosso = i16::from_le_bytes([bytes[8 * i + 2 * k], bytes[8 * i + 2 * k + 1]]);
            assert!(
                (i32::from(nosso) - i32::from(quadro[k])).abs() <= 1,
                "elemento {i} componente {k}: nosso {nosso} crate {}",
                quadro[k]
            );
        }
    }
}

#[test]
fn filtro_quaternio_igual_ao_crate_com_tolerancia_de_um() {
    let mut g = Gerador(17);
    let quats: Vec<[f32; 4]> = (0..500)
        .map(|_| {
            let mut q = [0f32; 4];
            for c in q.iter_mut() {
                *c = (g.ate(2001) as f32 / 1000.0) - 1.0;
            }
            let n = q.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
            q.map(|c| c / n)
        })
        .collect();
    let codificadas = encode_filter_quat(&quats, 16);
    let mut bytes: Vec<u8> = codificadas
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut referencia = codificadas.clone();
    decode_filter_quat(&mut referencia);
    filtros::quaternio(&mut bytes);
    for (i, quadro) in referencia.iter().enumerate() {
        for k in 0..4 {
            let nosso = i16::from_le_bytes([bytes[8 * i + 2 * k], bytes[8 * i + 2 * k + 1]]);
            assert!(
                (i32::from(nosso) - i32::from(quadro[k])).abs() <= 1,
                "quat {i} componente {k}: nosso {nosso} crate {}",
                quadro[k]
            );
        }
    }
}

#[test]
fn filtro_exponencial_igual_ao_crate() {
    let mut g = Gerador(23);
    let valores: Vec<[f32; 1]> = (0..400)
        .map(|_| [((g.ate(200_001) as f32) - 100_000.0) / 37.0])
        .collect();
    let codificadas = encode_filter_exp::<1>(&valores, 24, EncodeExpMode::Separate);
    let mut bytes: Vec<u8> = codificadas
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut referencia = codificadas.clone();
    decode_filter_exp(&mut referencia);
    filtros::exponencial(&mut bytes);
    for (i, quadro) in referencia.iter().enumerate() {
        let nosso = u32::from_le_bytes([
            bytes[4 * i],
            bytes[4 * i + 1],
            bytes[4 * i + 2],
            bytes[4 * i + 3],
        ]);
        assert_eq!(nosso, quadro[0], "palavra {i}");
    }
}

use crate::gltf::Limites;
use crate::gltf::acessor::Visao;
use crate::gltf::erro::ErroGltf;
use crate::gltf::json::Raiz;
use serde_json::{Value, json};

fn raiz_de(valor: Value) -> Raiz {
    serde_json::from_value(valor).expect("raiz de teste")
}

/// Descomprime um bufferView comprimido sozinho (buffer 0 = `comp`), com a extensão dada e o
/// tamanho do bufferView core (`count × byteStride` quando for válido).
fn descomprimir_um(
    comp: &[u8],
    extensao: Value,
    tamanho_core: usize,
    limites: &Limites,
) -> Result<Vec<u8>, ErroGltf> {
    // Como nos arquivos: o bufferView core aponta para o buffer 1 (o reserva), sem dados.
    let raiz = raiz_de(json!({
        "extensionsUsed": ["EXT_meshopt_compression"],
        "buffers": [{"byteLength": comp.len()}, {"byteLength": tamanho_core}],
        "bufferViews": [{
            "buffer": 1,
            "byteOffset": 0,
            "byteLength": tamanho_core,
            "extensions": {"EXT_meshopt_compression": extensao}
        }],
    }));
    let visoes = super::descomprimir(&raiz, &[Some(comp), None], 1 << 30, limites, &[true])?;
    match visoes.into_iter().next() {
        Some(Visao::Descomprimida(bytes)) => Ok(bytes),
        _ => panic!("o bufferView deveria estar descomprimido"),
    }
}

fn ext(passo: usize, contagem: usize, modo: &str, filtro: Option<&str>, comp_len: usize) -> Value {
    let mut e = json!({
        "buffer": 0,
        "byteOffset": 0,
        "byteLength": comp_len,
        "byteStride": passo,
        "count": contagem,
        "mode": modo,
    });
    if let Some(f) = filtro {
        e["filter"] = json!(f);
    }
    e
}

/// R5: o limite de triângulos soma os bufferViews descomprimidos (antes conferia cada um).
#[test]
fn limite_de_triangulos_soma_entre_bufferviews() {
    let idx: Vec<u32> = vec![0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5];
    let comp = encode_index_buffer(&idx, 6).unwrap();
    // Cinco bufferViews iguais de 4 triângulos cada: 4, 8, 12, 16, 20.
    let mut bin = Vec::new();
    let mut visoes = Vec::new();
    for _ in 0..5 {
        let inicio = bin.len();
        bin.extend_from_slice(&comp);
        visoes.push(json!({
            "buffer": 1,
            "byteOffset": 0,
            "byteLength": 48,
            "extensions": {"EXT_meshopt_compression": {
                "buffer": 0, "byteOffset": inicio, "byteLength": comp.len(),
                "byteStride": 4, "count": 12, "mode": "TRIANGLES"
            }}
        }));
    }
    let raiz = raiz_de(json!({
        "extensionsUsed": ["EXT_meshopt_compression"],
        "buffers": [{"byteLength": bin.len()}, {"byteLength": 240}],
        "bufferViews": visoes,
    }));
    let limites = Limites {
        max_triangulos_lidos: 12,
        ..Limites::default()
    };
    let erro = super::descomprimir(&raiz, &[Some(&bin), None], 1 << 30, &limites, &[true; 5])
        .expect_err("o quarto bufferView passa de 12 triângulos");
    match erro {
        ErroGltf::LimiteExcedido { valor, maximo, .. } => {
            assert_eq!((valor, maximo), (16, 12));
        }
        outro => panic!("esperado LimiteExcedido, veio {outro:?}"),
    }
}

/// M2: NORMAL octaédrico de 8 bits (stride 4) e de 16 bits (stride 8), vértice a vértice, pelo
/// caminho completo (decodificador de atributos mais o filtro).
#[test]
fn normal_octaedrico_de_8_e_16_bits_vertice_a_vertice() {
    let mut g = Gerador(31);
    let normais: Vec<[f32; 4]> = (0..200)
        .map(|_| {
            let x = (g.ate(2001) as f32 / 1000.0) - 1.0;
            let y = (g.ate(2001) as f32 / 1000.0) - 1.0;
            let z = if g.ate(2) == 0 { 1.0 } else { -1.0 };
            let n = (x * x + y * y + z * z).sqrt().max(1e-6);
            [x / n, y / n, z / n, 0.25]
        })
        .collect();
    let limites = Limites::default();

    let quadros8 = encode_filter_oct::<i8>(&normais, 8);
    let bytes8: Vec<[u8; 4]> = quadros8.iter().map(|q| q.map(|v| v as u8)).collect();
    let comp8 = encode_vertex_buffer_level(&bytes8, 2, Some(0)).unwrap();
    let saida8 = descomprimir_um(
        &comp8,
        ext(
            4,
            normais.len(),
            "ATTRIBUTES",
            Some("OCTAHEDRAL"),
            comp8.len(),
        ),
        4 * normais.len(),
        &limites,
    )
    .unwrap();
    for (i, n) in normais.iter().enumerate() {
        let d: Vec<f32> = (0..3)
            .map(|k| f32::from(saida8[4 * i + k] as i8) / 127.0)
            .collect();
        for k in 0..3 {
            assert!(
                (d[k] - n[k]).abs() < 0.03,
                "normal {i} (8 bits) componente {k}: {} vs {}",
                d[k],
                n[k]
            );
        }
        assert_eq!(
            saida8[4 * i + 3],
            quadros8[i][3] as u8,
            "o quarto componente passa sem filtro"
        );
    }

    let quadros16 = encode_filter_oct::<i16>(&normais, 16);
    let comp16 = encode_vertex_buffer_level(&quadros16, 2, Some(0)).unwrap();
    let saida16 = descomprimir_um(
        &comp16,
        ext(
            8,
            normais.len(),
            "ATTRIBUTES",
            Some("OCTAHEDRAL"),
            comp16.len(),
        ),
        8 * normais.len(),
        &limites,
    )
    .unwrap();
    for (i, n) in normais.iter().enumerate() {
        for k in 0..3 {
            let v = i16::from_le_bytes([saida16[8 * i + 2 * k], saida16[8 * i + 2 * k + 1]]);
            let d = f32::from(v) / 32767.0;
            assert!(
                (d - n[k]).abs() < 1e-3,
                "normal {i} (16 bits) componente {k}: {d} vs {}",
                n[k]
            );
        }
    }
}

/// M6: regras que o código já tem (e a especificação admite): `count` zero, `filter` NONE
/// explícito em TRIANGLES, e recusa antes de decodificar quando o stride não combina com o filtro.
#[test]
fn regras_de_modo_filtro_e_contagem() {
    let limites = Limites::default();

    // count 0: não decodifica nada e não lê dados.
    let vazio = descomprimir_um(&[], ext(4, 0, "ATTRIBUTES", None, 0), 0, &limites).unwrap();
    assert!(vazio.is_empty());

    // filter "NONE" explícito num TRIANGLES é válido.
    let idx: Vec<u32> = vec![0, 1, 2, 2, 1, 3];
    let comp = encode_index_buffer(&idx, 4).unwrap();
    let bytes = descomprimir_um(
        &comp,
        ext(4, 6, "TRIANGLES", Some("NONE"), comp.len()),
        24,
        &limites,
    )
    .unwrap();
    let lidos: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(lidos, decode_index_buffer::<u32>(&comp, 6).unwrap());

    // OCTAHEDRAL com stride 12 e EXPONENTIAL com stride 6: recusados antes de decodificar (o
    // EXPONENTIAL cai na regra geral do ATTRIBUTES, stride múltiplo de 4).
    for (passo, filtro, esperado) in [
        (12usize, "OCTAHEDRAL", "OCTAHEDRAL exige byteStride 4 ou 8"),
        (6usize, "EXPONENTIAL", "múltiplo de 4"),
    ] {
        let erro = descomprimir_um(
            &[0xa0],
            ext(passo, 1, "ATTRIBUTES", Some(filtro), 1),
            passo,
            &limites,
        )
        .expect_err("stride que não combina com o filtro");
        assert!(matches!(erro, ErroGltf::DadoInvalido { .. }), "{erro:?}");
        assert!(erro.to_string().contains(esperado), "{erro}");
    }
}

/// M7: `count × byteStride` que estoura dá `DadoInvalido` (antes dava `LimiteExcedido` com
/// `u64::MAX`, uma mensagem sem sentido).
#[test]
fn estouro_de_count_vezes_stride_tem_mensagem_propria() {
    let limites = Limites::default();
    let erro = descomprimir_um(
        &[0xa0],
        ext(8, 1usize << 62, "ATTRIBUTES", None, 1),
        0,
        &limites,
    )
    .expect_err("estouro");
    assert!(matches!(erro, ErroGltf::DadoInvalido { .. }), "{erro:?}");
    assert!(erro.to_string().contains("não cabe na memória"), "{erro}");
}

/// D2: a proporção por modo, pura: passa no limite e barra logo acima dele.
#[test]
fn proporcao_por_modo_no_limite() {
    // ATTRIBUTES: 64 bytes por byte comprimido.
    assert!(super::conferir_proporcao(super::Modo::Atributos, 4, 100, 100, 6400).is_ok());
    assert!(super::conferir_proporcao(super::Modo::Atributos, 4, 100, 100, 6401).is_err());
    // TRIANGLES com stride 4: 3 × 4 = 12 bytes por byte comprimido.
    assert!(super::conferir_proporcao(super::Modo::Triangulos, 4, 30, 100, 1200).is_ok());
    assert!(super::conferir_proporcao(super::Modo::Triangulos, 4, 30, 100, 1201).is_err());
    // INDICES com stride 2: 2 bytes por byte comprimido, e o mínimo de 1 + count + 4 bytes.
    assert!(super::conferir_proporcao(super::Modo::Indices, 2, 10, 15, 20).is_ok());
    assert!(super::conferir_proporcao(super::Modo::Indices, 2, 10, 14, 20).is_err());
}

/// Fuzz diferencial da sequência de índices (0xd1): o que o crate decodifica, o nosso também,
/// com os mesmos bytes; o que ele recusa, o nosso recusa.
#[test]
fn fuzz_sequencia_contra_o_crate() {
    let mut g = Gerador(0x5eed);
    let mut aceitos = 0usize;
    for _ in 0..2000 {
        let n = 1 + g.ate(60) as usize;
        let seq: Vec<u32> = (0..n).map(|_| g.ate(500) as u32).collect();
        let mut comp = encode_index_sequence(&seq, 500).unwrap();
        for _ in 0..(1 + g.ate(3)) {
            match g.ate(3) {
                0 if comp.len() > 1 => {
                    let k = 1 + g.ate(comp.len() as u64 - 1) as usize;
                    comp[k] = g.byte();
                }
                1 if comp.len() > 6 => {
                    let novo = comp.len() - 1 - g.ate(4) as usize;
                    comp.truncate(novo);
                }
                _ => comp.push(g.byte()),
            }
        }
        let mut saida = Vec::new();
        let nosso = codec::decodificar_sequencia(&comp, n, 4, &mut saida);
        let crate_ok = decode_index_sequence::<u32>(&comp, n).ok();
        match (nosso.is_ok(), crate_ok) {
            (true, Some(b)) => {
                let b: Vec<u8> = b.iter().flat_map(|x| x.to_le_bytes()).collect();
                assert_eq!(saida, b);
                aceitos += 1;
            }
            (false, None) => {}
            (ok, r) => panic!("nosso ok={ok} e crate ok={} divergem", r.is_some()),
        }
    }
    assert!(aceitos > 100, "aceitos {aceitos}");
}

/// D1: o teto do total descomprimido é o menor entre o que sobra do tamanho máximo e 64 vezes
/// o tamanho do arquivo.
#[test]
fn orcamento_e_o_menor_entre_o_que_sobra_e_o_fator() {
    // Arquivo pequeno: o fator limita (1 KiB, 64 KiB de dados descomprimidos).
    assert_eq!(super::orcamento(1 << 30, 1024), 64 * 1024);
    // Arquivo perto do máximo: o que sobra limita.
    assert_eq!(super::orcamento(1 << 20, 1 << 19), 1 << 19);
    // Arquivo que já passa do máximo: nada sobra.
    assert_eq!(super::orcamento(100, 200), 0);
}

/// M4 da segunda revisão: `count = 0` também passa pelo decodificador, então os bytes
/// comprimidos têm de ser exatamente a codificação de zero elementos (cabeçalho e cauda, sem
/// sobra). Antes, com `count` zero o decodificador nem rodava, e bytes sobrando passavam calados.
/// A especificação diz que `byteLength` do bufferView é `byteStride × count` (zero aqui), e
/// o dado comprimido é um fluxo do codec, que o meshoptimizer recusa quando não bate. Sem
/// nenhum byte comprimido não há dado a decodificar, e isso continua aceito (ver
/// `regras_de_modo_filtro_e_contagem`).
#[test]
fn count_zero_exige_a_codificacao_exata_de_zero_elementos() {
    let limites = Limites::default();
    let vazio_vertices: Vec<[u8; 4]> = Vec::new();
    let comp_atributos = encode_vertex_buffer_level(&vazio_vertices, 2, Some(0)).unwrap();
    let ok = descomprimir_um(
        &comp_atributos,
        ext(4, 0, "ATTRIBUTES", None, comp_atributos.len()),
        0,
        &limites,
    )
    .expect("a codificação de zero atributos é válida");
    assert!(ok.is_empty());
    let mut com_sobra = comp_atributos.clone();
    com_sobra.push(0);
    assert!(
        descomprimir_um(
            &com_sobra,
            ext(4, 0, "ATTRIBUTES", None, com_sobra.len()),
            0,
            &limites
        )
        .is_err(),
        "um byte sobrando não é a codificação de zero atributos"
    );

    let vazio_indices: Vec<u32> = Vec::new();
    let comp_triangulos = encode_index_buffer(&vazio_indices, 0).unwrap();
    descomprimir_um(
        &comp_triangulos,
        ext(2, 0, "TRIANGLES", None, comp_triangulos.len()),
        0,
        &limites,
    )
    .expect("a codificação de zero triângulos é válida");
    let mut com_sobra = comp_triangulos.clone();
    com_sobra.push(0);
    assert!(
        descomprimir_um(
            &com_sobra,
            ext(2, 0, "TRIANGLES", None, com_sobra.len()),
            0,
            &limites
        )
        .is_err(),
        "um byte sobrando não é a codificação de zero triângulos"
    );

    let comp_sequencia = encode_index_sequence(&vazio_indices, 0).unwrap();
    descomprimir_um(
        &comp_sequencia,
        ext(2, 0, "INDICES", None, comp_sequencia.len()),
        0,
        &limites,
    )
    .expect("a codificação de zero índices é válida");
    let mut com_sobra = comp_sequencia.clone();
    com_sobra.push(0);
    assert!(
        descomprimir_um(
            &com_sobra,
            ext(2, 0, "INDICES", None, com_sobra.len()),
            0,
            &limites
        )
        .is_err(),
        "um byte sobrando não é a codificação de zero índices"
    );
}
