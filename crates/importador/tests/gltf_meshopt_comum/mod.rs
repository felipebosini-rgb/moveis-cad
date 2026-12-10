//! Montador compartilhado dos testes de `EXT_meshopt_compression`: um modelo com o BIN
//! (buffer 0, dados comprimidos), a reserva (buffer 1) e a medição de uma chapa.

#![allow(dead_code)]

use crate::gltf_comum::*;
use importador::gltf::ler_glb_com_recursos;
use importador::recursos::RecursosEmMemoria;
use serde_json::{Value, json};

/// Bytes little-endian de uma lista de vetores de componentes de 4 bytes ou menos.
pub fn bytes_f32<const N: usize>(v: &[[f32; N]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn bytes_u32<const N: usize>(v: &[[u32; N]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn bytes_i8<const N: usize>(v: &[[i8; N]]) -> Vec<u8> {
    v.iter().flatten().map(|x| *x as u8).collect()
}

pub fn bytes_i16<const N: usize>(v: &[[i16; N]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn bytes_u16<const N: usize>(v: &[[u16; N]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn bytes_u32_lista(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Codifica vértices com o codec de vértices versão 0 (cabeçalho `0xa0`), a única que a
/// `EXT_meshopt_compression` admite. O padrão do crate `meshopt` é a versão 1 (`0xa1`), que
/// a EXT não permite e que o leitor recusa.
pub fn codificar_vertices<T>(vertices: &[T]) -> Vec<u8> {
    meshopt::encode_vertex_buffer_level(vertices, 2, Some(0)).expect("codificação")
}

/// Um modelo com buffer 0 = BIN do `.glb` (dados comprimidos) e buffer 1 = reserva. O
/// reserva guarda o conteúdo descomprimido de cada bufferView; ele só tem dados (e é
/// usado pelo leitor) quando `com_reserva` é verdadeiro. Sem ele, o buffer 1 é um
/// placeholder sem `uri`, como nos arquivos que exigem a extensão.
pub struct Modelo {
    pub doc: Doc,
    reserva: Vec<u8>,
    pub com_reserva: bool,
    /// O buffer 1 (reserva) leva `EXT_meshopt_compression.fallback: true`.
    pub reserva_fallback: bool,
}

impl Modelo {
    pub fn novo() -> Self {
        Self {
            doc: Doc::novo(),
            reserva: Vec::new(),
            com_reserva: false,
            reserva_fallback: false,
        }
    }

    /// Declara as extensões usadas (`extensionsUsed`).
    pub fn usar(&mut self, nomes: &[&str]) {
        self.doc.raiz["extensionsUsed"] = json!(nomes);
    }

    /// Cria um bufferView comprimido: os `comprimidos` vão para o BIN (buffer 0) e o
    /// bufferView core aponta para a reserva, com o conteúdo `descomprimido`.
    pub fn visao_comprimida(
        &mut self,
        comprimidos: &[u8],
        mut extensao: Value,
        descomprimido: &[u8],
    ) -> usize {
        let bin = &mut self.doc.bin;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let inicio = bin.len();
        bin.extend_from_slice(comprimidos);
        extensao["buffer"] = json!(0);
        extensao["byteOffset"] = json!(inicio);
        extensao["byteLength"] = json!(comprimidos.len());

        while !self.reserva.len().is_multiple_of(4) {
            self.reserva.push(0);
        }
        let deslocamento = self.reserva.len();
        self.reserva.extend_from_slice(descomprimido);
        // Como o gltfpack: atributos trazem o byteStride também no bufferView core (o layout dos
        // dados descomprimidos); índices não trazem (são compactos).
        let mut visao = json!({
            "buffer": 1,
            "byteOffset": deslocamento,
            "byteLength": descomprimido.len(),
            "extensions": {"EXT_meshopt_compression": extensao.clone()}
        });
        if extensao["mode"] == "ATTRIBUTES" {
            visao["byteStride"] = extensao["byteStride"].clone();
        }
        let lista = self.doc.raiz["bufferViews"]
            .as_array_mut()
            .expect("lista de bufferViews");
        lista.push(visao);
        lista.len() - 1
    }

    /// Bytes do `.glb` com os buffers deste modelo.
    pub fn glb(&mut self) -> Vec<u8> {
        let bin = self.doc.bin.len();
        let reserva = self.reserva.len();
        let mut buffer_reserva = json!({"byteLength": reserva});
        if self.com_reserva {
            buffer_reserva["uri"] = json!("reserva.bin");
        }
        if self.reserva_fallback {
            buffer_reserva["extensions"] = json!({"EXT_meshopt_compression": {"fallback": true}});
        }
        self.doc.raiz["buffers"] = json!([{"byteLength": bin}, buffer_reserva]);
        montar_glb(&self.doc.raiz, Some(&self.doc.bin))
    }

    /// Os recursos em memória deste modelo (o reserva, se `com_reserva`).
    pub fn recursos(&self) -> RecursosEmMemoria {
        if self.com_reserva {
            RecursosEmMemoria::novo().com("reserva.bin", self.reserva.clone())
        } else {
            RecursosEmMemoria::novo()
        }
    }

    /// Lê o modelo; o reserva (se usado) é entregue pelos recursos em memória.
    pub fn ler(&mut self) -> Result<importador::gltf::Cena, ErroGltf> {
        self.ler_com(Opcoes::default())
    }

    pub fn ler_com(&mut self, opcoes: Opcoes) -> Result<importador::gltf::Cena, ErroGltf> {
        let bytes = self.glb();
        ler_glb_com_recursos(&bytes, &self.recursos(), &opcoes)
    }

    pub fn ler_ok(&mut self) -> importador::gltf::Cena {
        self.ler().expect("leitura deveria funcionar")
    }
}

/// Extensão (sem `buffer`/`byteOffset`/`byteLength`, que `visao_comprimida` preenche).
pub fn ext(byte_stride: usize, count: usize, mode: &str, filter: Option<&str>) -> Value {
    let mut e = json!({"byteStride": byte_stride, "count": count, "mode": mode});
    if let Some(f) = filter {
        e["filter"] = json!(f);
    }
    e
}

/// Os 8 vértices da caixa e os 36 índices de triângulos, em metros.
pub fn caixa(c: f32, l: f32, e: f32) -> ([[f32; 3]; 8], [u32; 36]) {
    caixa_metros(c, l, e)
}

/// Cena da chapa sem compressão (referência).
pub fn chapa_sem_compressao(c: f32, l: f32, e: f32) -> importador::gltf::Cena {
    let (pontos, indices) = caixa(c, l, e);
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&pontos);
    let ind = doc.acessor_indices_u32(&indices);
    let m = doc.malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    doc.ler_ok()
}

/// Forma canônica de um triângulo: a rotação dos três cantos com o menor canto primeiro.
/// O codificador de índices do meshopt preserva o triângulo (mesmo sentido), mas pode
/// girar os cantos dele; por isso a comparação é feita nesta forma.
fn canonico(t: &[[f64; 3]; 3]) -> [[u64; 3]; 3] {
    let bits = |p: &[f64; 3]| [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
    let v = [bits(&t[0]), bits(&t[1]), bits(&t[2])];
    (0..3)
        .map(|k| [v[k], v[(k + 1) % 3], v[(k + 2) % 3]])
        .min()
        .expect("três rotações")
}

/// Os triângulos de uma malha, em forma canônica e ordenados.
pub fn triangulos_canonicos(malha: &importador::gltf::Malha) -> Vec<[[u64; 3]; 3]> {
    let mut lista: Vec<_> = malha
        .triangulos
        .iter()
        .map(|t| canonico(&t.posicoes))
        .collect();
    lista.sort();
    lista
}

/// Afirma que duas cenas têm a mesma geometria: nós (com as medições de chapa) iguais e,
/// em cada malha, os mesmos triângulos (a menos da rotação dos cantos de cada um).
pub fn assert_mesma_geometria(a: &importador::gltf::Cena, b: &importador::gltf::Cena) {
    assert_eq!(a.nos, b.nos, "nós e medições devem ser iguais");
    assert_eq!(a.malhas.len(), b.malhas.len(), "número de malhas");
    for (ma, mb) in a.malhas.iter().zip(&b.malhas) {
        assert_eq!(ma.nome, mb.nome);
        assert_eq!(
            triangulos_canonicos(ma),
            triangulos_canonicos(mb),
            "triângulos"
        );
    }
}
