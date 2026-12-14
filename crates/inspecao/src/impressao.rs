//! Impressão canônica de geometria (Q8d).
//!
//! Produz um hash SHA-256 (64 caracteres hexadecimais minúsculos) que depende exclusivamente da
//! geometria visível (em milímetros no espaço do mundo do bloco, quantizada em grade de 0,01 mm),
//! do mapeamento de textura (UVs quantizadas e a marca `uv_para_veio`, N8) e do conteúdo visual
//! dos materiais (cor base, opacidade, vidro e SHA-256 dos bytes da textura).
//!
//! Nomes de nós, malhas, materiais ou texturas, dados extras, ordem dos nós e ordem dos
//! triângulos não afetam a impressão. Assim, o mesmo bloco exportado em formatos diferentes
//! (por exemplo `.glb` e `.obj`) gera exatamente a mesma impressão e pode ser deduplicado.

use importador::CodigoDeOcorrencia;
use importador::cena::Cena;
use sha2::{Digest, Sha256};

use crate::exame::{no_esta_oculto, transformar_mm};

/// Prefixo de domínio incluído no SHA-256 para versionar a forma canônica (v2: inclui UVs e
/// `uv_para_veio`, N8). A impressão não é gravada no arquivo (só serve para deduplicar), então a
/// troca de versão não invalida dado salvo.
const PREFIXO_CANONICO: &[u8] = b"axiordos:geometria:v2\0";

/// Chave canônica puramente visual de um material (sem nomes nem extras).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ChaveMaterial {
    cor_base: [i32; 4],
    opacidade: i32,
    vidro: bool,
    hash_textura: Option<[u8; 32]>,
}

impl ChaveMaterial {
    /// Material visual padrão (branco opaco sem textura), equivalente a triângulo sem material.
    const PADRAO: Self = Self {
        cor_base: [1000, 1000, 1000, 1000],
        opacidade: 1000,
        vidro: false,
        hash_textura: None,
    };
}

/// Canto de um triângulo na forma canônica: vértice em centésimos de mm e, quando há UV, a UV em
/// milionésimos (o mapeamento faz parte da geometria visível: veio e pintura).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CantoCanonico {
    vertice: [i64; 3],
    uv: Option<[i64; 2]>,
}

/// Triângulo na forma canônica: chave visual do material, 3 cantos rotacionados ciclicamente para
/// começar no menor canto (preservando a orientação, winding) e a marca de veio (`None` sem UV).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TrianguloCanonico {
    material: ChaveMaterial,
    cantos: [CantoCanonico; 3],
    uv_para_veio: Option<bool>,
}

/// Calcula a impressão canônica de geometria de `cena` em SHA-256 hexadecimal minúsculo (64 chars).
///
/// Regras da forma canônica:
/// - Nós ocultos (`extras.skp.visivel == false`, ocorrência `NoOculto` e seus descendentes) são
///   ignorados.
/// - Cada vértice é transformado para o espaço do mundo em mm (`matriz_global` × `mm_por_unidade`)
///   e arredondado para múltiplos inteiros de `0,01 mm` (`(v * 100.0).round() as i64`, sem `-0`).
/// - Cada triângulo é rotacionado ciclicamente para que o menor canto (vértice + UV) fique primeiro,
///   preservando o sentido dos vértices (orientação/winding).
/// - UVs (quantizadas em 1e-6) e `uv_para_veio` entram quando o triângulo tem UV: dois blocos com o
///   mapeamento girado, ou com pintura herdada, não são o mesmo recurso (N8).
/// - Materiais entram apenas pelo conteúdo visual (`cor_base` em 1/1000, `opacidade` em 1/1000,
///   `vidro` e SHA-256 dos bytes da textura de cor base, se houver), sem nomes nem `extras`.
/// - Todos os triângulos visíveis são ordenados deterministicamente antes de alimentar o SHA-256.
pub fn impressao_de_geometria(cena: &Cena) -> String {
    let mm = if cena.mm_por_unidade.is_finite() && cena.mm_por_unidade > 0.0 {
        cena.mm_por_unidade
    } else {
        1.0
    };

    // 1. Identifica nós ocultos e propaga para descendentes (cena.nos está em pré-ordem).
    let mut oculto = vec![false; cena.nos.len()];
    for (idx, no) in cena.nos.iter().enumerate() {
        if no_esta_oculto(no) {
            oculto[idx] = true;
        }
    }
    for oc in &cena.ocorrencias {
        if oc.codigo == CodigoDeOcorrencia::NoOculto
            && let Some(idx) = oc.no
            && let Some(slot) = oculto.get_mut(idx)
        {
            *slot = true;
        }
    }
    for (idx, no) in cena.nos.iter().enumerate() {
        if no.pai.and_then(|p| oculto.get(p).copied()).unwrap_or(false) {
            oculto[idx] = true;
        }
    }

    // 2. Pré-calcula o SHA-256 dos bytes de cada textura e a chave visual de cada material.
    let hashes_texturas: Vec<Option<[u8; 32]>> = cena
        .texturas
        .iter()
        .map(|tex| {
            tex.bytes
                .as_deref()
                .filter(|b| !b.is_empty())
                .map(|b| Sha256::digest(b).into())
        })
        .collect();

    let chaves_materiais: Vec<ChaveMaterial> = cena
        .materiais
        .iter()
        .map(|mat| {
            let hash_textura = mat
                .textura_cor_base
                .and_then(|idx| hashes_texturas.get(idx).copied().flatten());
            ChaveMaterial {
                cor_base: [
                    quantizar_milesimos(mat.cor_base[0]),
                    quantizar_milesimos(mat.cor_base[1]),
                    quantizar_milesimos(mat.cor_base[2]),
                    quantizar_milesimos(mat.cor_base[3]),
                ],
                opacidade: quantizar_milesimos(mat.opacidade),
                vidro: mat.vidro,
                hash_textura,
            }
        })
        .collect();

    // 3. Coleta todos os triângulos visíveis em forma canônica.
    let mut triangulos: Vec<TrianguloCanonico> = Vec::new();
    for (idx_no, no) in cena.nos.iter().enumerate() {
        if oculto[idx_no] {
            continue;
        }
        let Some(idx_malha) = no.malha else {
            continue;
        };
        let Some(malha) = cena.malhas.get(idx_malha) else {
            continue;
        };
        triangulos.reserve(malha.triangulos.len());
        for tri in &malha.triangulos {
            let p0 = transformar_mm(&no.matriz_global, tri.posicoes[0], mm);
            let p1 = transformar_mm(&no.matriz_global, tri.posicoes[1], mm);
            let p2 = transformar_mm(&no.matriz_global, tri.posicoes[2], mm);
            if !(ponto_finito(p0) && ponto_finito(p1) && ponto_finito(p2)) {
                continue;
            }
            let canto = |k: usize, p: [f64; 3]| CantoCanonico {
                vertice: quantizar_ponto_mm(p),
                uv: tri.uvs.map(|uvs| quantizar_uv(uvs[k])),
            };
            let material = tri
                .material
                .and_then(|m| chaves_materiais.get(m).copied())
                .unwrap_or(ChaveMaterial::PADRAO);
            triangulos.push(TrianguloCanonico {
                material,
                cantos: canonizar_triangulo(canto(0, p0), canto(1, p1), canto(2, p2)),
                uv_para_veio: tri.uvs.map(|_| tri.uv_para_veio),
            });
        }
    }

    // 4. Ordenação determinística (ordem total) e cálculo do SHA-256.
    triangulos.sort_unstable();

    let mut hasher = Sha256::new();
    hasher.update(PREFIXO_CANONICO);
    hasher.update((triangulos.len() as u64).to_le_bytes());
    for tri in &triangulos {
        for c in tri.material.cor_base {
            hasher.update(c.to_le_bytes());
        }
        hasher.update(tri.material.opacidade.to_le_bytes());
        hasher.update([u8::from(tri.material.vidro)]);
        match tri.material.hash_textura {
            None => hasher.update([0u8]),
            Some(h) => {
                hasher.update([1u8]);
                hasher.update(h);
            }
        }
        for canto in tri.cantos {
            for coord in canto.vertice {
                hasher.update(coord.to_le_bytes());
            }
            match canto.uv {
                None => hasher.update([0u8]),
                Some([u, v]) => {
                    hasher.update([1u8]);
                    hasher.update(u.to_le_bytes());
                    hasher.update(v.to_le_bytes());
                }
            }
        }
        match tri.uv_para_veio {
            None => hasher.update([0u8]),
            Some(veio) => hasher.update([1u8, u8::from(veio)]),
        }
    }

    hex_minusculo(&hasher.finalize())
}

/// Verifica se as três coordenadas de um ponto são finitas.
fn ponto_finito(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

/// Quantiza uma coordenada em milímetros para múltiplos inteiros de `0,01 mm`, evitando `-0`.
fn quantizar_centesimos_mm(v: f64) -> i64 {
    let escalado = (v * 100.0).round();
    if escalado == 0.0 { 0 } else { escalado as i64 }
}

/// Quantiza um ponto 3D em milímetros para centésimos de mm.
fn quantizar_ponto_mm(p: [f64; 3]) -> [i64; 3] {
    [
        quantizar_centesimos_mm(p[0]),
        quantizar_centesimos_mm(p[1]),
        quantizar_centesimos_mm(p[2]),
    ]
}

/// Quantiza um componente de cor/opacidade (faixa 0..1) em milésimos (1/1000), evitando `-0`.
fn quantizar_milesimos(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let escalado = (v * 1000.0).round();
    if escalado == 0.0 { 0 } else { escalado as i32 }
}

/// Quantiza uma UV em milionésimos (1e-6), evitando `-0` e valores não finitos.
fn quantizar_uv(uv: [f64; 2]) -> [i64; 2] {
    let q = |v: f64| {
        if !v.is_finite() {
            return 0;
        }
        let escalado = (v * 1e6).round();
        if escalado == 0.0 { 0 } else { escalado as i64 }
    };
    [q(uv[0]), q(uv[1])]
}

/// Rotaciona ciclicamente os 3 cantos do triângulo para começar no menor canto, preservando a
/// orientação (winding).
fn canonizar_triangulo(
    c0: CantoCanonico,
    c1: CantoCanonico,
    c2: CantoCanonico,
) -> [CantoCanonico; 3] {
    let r0 = [c0, c1, c2];
    let r1 = [c1, c2, c0];
    let r2 = [c2, c0, c1];
    r0.min(r1).min(r2)
}

/// Converte bytes em hexadecimal minúsculo.
fn hex_minusculo(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut saida = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        saida.push(char::from(DIGITOS[usize::from(b >> 4)]));
        saida.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    saida
}
