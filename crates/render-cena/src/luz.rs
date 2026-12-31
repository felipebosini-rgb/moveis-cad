//! Luz da foto final: o sol e o céu do Realista, nas mesmas unidades, para o arquivo de cena v3.
//!
//! - O sol sai em lux por canal, num plano perpendicular (a conta é a de
//!   [`FontesDeLuz::de_opcoes`], a mesma do Realista), com a direção para o sol no espaço glTF.
//! - O céu sai como uma imagem Radiance `.hdr` (RGBE, sem compressão) em cd/m². A tabela do
//!   programa tem o +Y no centro e o azimute cresce no sentido horário; o Cycles conta outro
//!   azimute, e [`deslocar_para_o_cycles`] troca a ordem das colunas.
//! - A `intensidade_ceu` das opções do Realista não entra: o céu traçado é físico.
//!
//! Espaço: as direções do programa são Z para cima; as da cena gravada são glTF (Y para cima),
//! a conversão de [`direcao_gltf`].

use vista3d::realista::ceu::{Ceu, hdr_embutido};
use vista3d::realista::indireta::{FontesDeLuz, TabelaDoCeu};
use vista3d::realista::opcoes::OpcoesRealista;
use vista3d::realista::texturas::fnv1a64;

/// Largura da tabela do céu procedural na foto (a altura é metade).
pub const LARGURA_DO_CEU_PROCEDURAL: usize = 2048;
/// Menor largura da imagem do HDR na foto.
pub const LARGURA_MINIMA_DO_HDR: usize = 512;
/// Maior largura da imagem do HDR na foto.
pub const LARGURA_MAXIMA_DO_HDR: usize = 4096;

/// O sol da foto, já no espaço glTF.
#[derive(Clone, Debug, PartialEq)]
pub struct SolDaFoto {
    /// Vetor unitário apontando para o sol.
    pub direcao: [f32; 3],
    /// Iluminância por canal, em lux, num plano perpendicular ao sol.
    pub lux: [f32; 3],
    /// Diâmetro angular do disco do sol, em graus.
    pub tamanho_graus: f32,
}

/// O céu da foto como arquivo: o nome que vai na cena e os bytes do `.hdr`.
#[derive(Clone, Debug, PartialEq)]
pub struct CeuHdr {
    /// `ceu_` + 16 dígitos hexadecimais do hash dos bytes + `.hdr`.
    pub nome: String,
    pub bytes: Vec<u8>,
}

/// A largura da tabela do céu para as opções dadas: 2048 no procedural; no HDR, a da imagem
/// limitada a [`LARGURA_MINIMA_DO_HDR`] e [`LARGURA_MAXIMA_DO_HDR`] e arredondada para múltiplo
/// de 4.
pub fn largura_do_ceu(ceu: &Ceu) -> usize {
    match ceu {
        Ceu::Procedural { .. } => LARGURA_DO_CEU_PROCEDURAL,
        Ceu::HdrEmbutido => largura_do_hdr(hdr_embutido().largura),
        Ceu::Hdr(imagem) => largura_do_hdr(imagem.largura),
    }
}

fn largura_do_hdr(largura: usize) -> usize {
    // Múltiplo de 4: o quarto de volta do azimute cai em coluna inteira.
    largura.clamp(LARGURA_MINIMA_DO_HDR, LARGURA_MAXIMA_DO_HDR) & !3
}

/// As fontes de luz do Realista para as opções dadas, com a tabela do céu da foto.
pub fn fontes_da_foto(opcoes: &OpcoesRealista) -> FontesDeLuz {
    FontesDeLuz::de_opcoes(opcoes, [0.0; 3], largura_do_ceu(&opcoes.ceu))
}

/// Do espaço do programa (Z para cima) para o glTF (Y para cima): `(x, y, z) -> (x, z, -y)`.
pub fn direcao_gltf(d: [f32; 3]) -> [f32; 3] {
    [d[0], d[2], -d[1]]
}

/// O sol da foto. Sem sol (abaixo do horizonte ou desligado), lux zero e direção (0, 0, 1) do
/// programa.
pub fn sol_da_foto(fontes: &FontesDeLuz) -> SolDaFoto {
    match &fontes.sol {
        Some(sol) => SolDaFoto {
            direcao: direcao_gltf(sol.direcao),
            lux: sol.lux,
            tamanho_graus: (2.0 * sol.cos_raio.clamp(-1.0, 1.0).acos()).to_degrees(),
        },
        None => SolDaFoto {
            direcao: direcao_gltf([0.0, 0.0, 1.0]),
            lux: [0.0; 3],
            tamanho_graus: 0.0,
        },
    }
}

/// O céu da foto como `.hdr`: a tabela deslocada para o azimute do Cycles, gravada, com o nome
/// pelo hash dos bytes.
///
/// # Panics
///
/// Se a largura da tabela não for múltipla de 4 (as que [`largura_do_ceu`] dá sempre são).
pub fn ceu_como_hdr(tabela: &TabelaDoCeu) -> CeuHdr {
    let pixels = deslocar_para_o_cycles(tabela);
    let bytes = gravar_hdr(tabela.largura, tabela.altura, &pixels);
    CeuHdr {
        nome: format!("ceu_{:016x}.hdr", fnv1a64(&bytes)),
        bytes,
    }
}

/// Os pixels da tabela na ordem do arquivo. A tabela do programa tem +Y no centro e u = 0,5 +
/// atan2(x, y)/2π; o Cycles usa u = 0,5 − atan2(y, x)/2π. Logo u_programa = u_cycles + 0,25:
/// a coluna j do arquivo é a coluna (j + largura/4) mod largura da tabela.
///
/// # Panics
///
/// Se a largura não for múltipla de 4.
pub fn deslocar_para_o_cycles(tabela: &TabelaDoCeu) -> Vec<[f32; 3]> {
    let largura = tabela.largura;
    assert_eq!(largura % 4, 0, "a largura do céu precisa ser múltipla de 4");
    let deslocamento = largura / 4;
    let mut saida = Vec::with_capacity(tabela.texels.len());
    for y in 0..tabela.altura {
        for j in 0..largura {
            saida.push(tabela.texels[y * largura + (j + deslocamento) % largura]);
        }
    }
    saida
}

/// Grava uma imagem Radiance `.hdr` plana (sem compressão), de cima para baixo.
///
/// # Panics
///
/// Se `pixels` não tiver `largura * altura` elementos.
pub fn gravar_hdr(largura: usize, altura: usize, pixels: &[[f32; 3]]) -> Vec<u8> {
    assert_eq!(
        pixels.len(),
        largura * altura,
        "pixels fora do tamanho da imagem"
    );
    let mut bytes =
        format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {altura} +X {largura}\n").into_bytes();
    bytes.reserve(pixels.len() * 4);
    for p in pixels {
        bytes.extend_from_slice(&rgbe(*p));
    }
    bytes
}

/// Um pixel em RGBE: a mantissa de 8 bits é a do canal maior, com expoente comum. Preto, ou
/// qualquer valor menor que 1e-32, vira `[0, 0, 0, 0]`. Valores negativos e não finitos viram 0.
fn rgbe(c: [f32; 3]) -> [u8; 4] {
    let maior = c.iter().copied().fold(0.0f32, f32::max);
    if !maior.is_finite() || maior < 1e-32 {
        return [0; 4];
    }
    // maior está em [2^(e-1), 2^e): o canal maior vai para [128, 256). Os canais são arredondados (não
    // truncados); se algum chega a 256, sobe o expoente e a escala cai pela metade.
    let mut e = maior.log2().floor() as i32 + 1;
    let mantissas = |e: i32| {
        let escala = 256.0 / 2f32.powi(e);
        let byte = |v: f32| {
            if v.is_finite() && v > 0.0 {
                (v * escala).round().min(256.0) as u32
            } else {
                0
            }
        };
        [byte(c[0]), byte(c[1]), byte(c[2])]
    };
    let mut m = mantissas(e);
    if m.iter().any(|&b| b >= 256) {
        e += 1;
        m = mantissas(e);
    }
    let expoente = e + 128;
    if !(1..=255).contains(&expoente) {
        return [0; 4];
    }
    [m[0] as u8, m[1] as u8, m[2] as u8, expoente as u8]
}

/// A luz da foto como a cena v3 a grava: o sol, o céu (que aponta para o `.hdr`) e os arquivos
/// que a foto grava junto, antes do JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct LuzDaCena {
    pub sol: crate::cena::Sol,
    pub ceu: crate::cena::Ceu,
    /// Nome e bytes de cada arquivo de luz a gravar na pasta.
    pub arquivos: Vec<(String, Vec<u8>)>,
}

/// A luz da foto para as opções do Realista dadas.
pub fn luz_da_cena(opcoes: &OpcoesRealista) -> LuzDaCena {
    let fontes = fontes_da_foto(opcoes);
    let sol = sol_da_foto(&fontes);
    let ceu = ceu_como_hdr(&fontes.ceu);
    LuzDaCena {
        sol: crate::cena::Sol {
            direcao: sol.direcao,
            lux: sol.lux,
            tamanho_graus: sol.tamanho_graus,
        },
        ceu: crate::cena::Ceu::Imagem {
            arquivo: ceu.nome.clone(),
        },
        arquivos: vec![(ceu.nome, ceu.bytes)],
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use vista3d::realista::hdr::ler_hdr;

    #[test]
    fn o_arquivo_gravado_volta_no_leitor_do_programa() {
        let (largura, altura) = (8, 4);
        // Preto exato em alguns pixels; o resto de 1e-3 a 1e3 em canais de tamanhos diferentes.
        let pixels: Vec<[f32; 3]> = (0..largura * altura)
            .map(|i| {
                if i % 5 == 0 {
                    [0.0; 3]
                } else {
                    let k = i as f32;
                    [0.001 * (1.0 + k), 3.0 + k * 0.7, 1000.0 / (1.0 + k)]
                }
            })
            .collect();
        let bytes = gravar_hdr(largura, altura, &pixels);
        let lido = ler_hdr(&bytes).expect("o leitor do programa aceita o arquivo gravado");
        assert_eq!((lido.largura, lido.altura), (largura, altura));
        for (a, b) in pixels.iter().zip(&lido.pixels) {
            let maior = a.iter().copied().fold(0.0f32, f32::max);
            if maior == 0.0 {
                assert_eq!(*b, [0.0; 3], "preto tem de voltar exato");
                continue;
            }
            // Erro por canal até 1/128 do maior canal (a mantissa tem 8 bits).
            for c in 0..3 {
                assert!(
                    (a[c] - b[c]).abs() <= maior / 128.0,
                    "{a:?} voltou como {b:?}"
                );
            }
        }
    }

    #[test]
    fn o_azimute_do_ceu_bate_com_o_do_cycles() {
        // Um ponto claro em +X e outro em +Y, céu escuro no resto (cd/m², valores de teste).
        let tabela = TabelaDoCeu::assar(64, 32, &|d: [f64; 3]| {
            let perto = |eixo: [f64; 3]| d[0] * eixo[0] + d[1] * eixo[1] + d[2] * eixo[2] > 0.98;
            if perto([1.0, 0.0, 0.0]) || perto([0.0, 1.0, 0.0]) {
                [100.0; 3]
            } else {
                [1.0; 3]
            }
        });
        let ceu = ceu_como_hdr(&tabela);
        let lido = ler_hdr(&ceu.bytes).expect("o .hdr do céu lê");
        let linha = 15; // perto do horizonte
        let perto_de = |j: usize, centro: usize| (j as i64 - centro as i64).abs() <= 2;
        let mut achou_x = false;
        let mut achou_y = false;
        for j in 0..64 {
            let claro = lido.pixel(j, linha)[0] > 10.0;
            if claro {
                // +X é a coluna 32 no Cycles (u = 0,5); +Y é a coluna 16 (u = 0,25).
                assert!(perto_de(j, 32) || perto_de(j, 16), "claro na coluna {j}");
                achou_x |= perto_de(j, 32);
                achou_y |= perto_de(j, 16);
            }
        }
        assert!(achou_x, "o ponto de +X não aparece na coluna 32");
        assert!(achou_y, "o ponto de +Y não aparece na coluna 16");
    }

    #[test]
    fn o_zenite_fica_nas_primeiras_linhas_do_arquivo() {
        // Luz só perto do zênite (+Z do programa): no arquivo, de cima para baixo, ela tem de estar
        // nas primeiras linhas. Um céu de cabeça para baixo passa no teste do equador e cai aqui.
        let tabela = TabelaDoCeu::assar(16, 8, &|d: [f64; 3]| {
            if d[2] > 0.9 { [100.0; 3] } else { [1.0; 3] }
        });
        let lido = ler_hdr(&ceu_como_hdr(&tabela).bytes).expect("o .hdr do céu lê");
        assert!(lido.pixel(0, 0)[0] > 10.0, "zênite claro na primeira linha");
        assert!(lido.pixel(0, 7)[0] < 10.0, "nadir escuro na última linha");
    }

    #[test]
    fn nome_do_ceu_e_o_hash_dos_bytes() {
        // Largura 8 (múltipla de 4, como as da foto); `uniforme` tem largura 2 e não serve aqui.
        let tabela = TabelaDoCeu::assar(8, 4, &|_| [2.0, 2.0, 2.0]);
        let ceu = ceu_como_hdr(&tabela);
        let hash = format!("ceu_{:016x}.hdr", fnv1a64(&ceu.bytes));
        assert_eq!(ceu.nome, hash);
        assert_eq!(ceu.nome.len(), 4 + 16 + 4);
    }

    #[test]
    fn largura_do_hdr_fica_entre_512_e_4096_e_multipla_de_4() {
        for (entrada, esperado) in [(100, 512), (1000, 1000), (1001, 1000), (5000, 4096)] {
            assert_eq!(largura_do_hdr(entrada), esperado, "entrada {entrada}");
        }
    }

    #[test]
    fn sem_sol_a_luz_e_zero_e_a_direcao_e_a_de_cima() {
        let fontes = FontesDeLuz::apagada();
        let sol = sol_da_foto(&fontes);
        assert_eq!(sol.lux, [0.0; 3]);
        assert_eq!(sol.direcao, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn direcao_do_programa_vira_gltf() {
        // x fica; z (cima) vira y; y do programa vira -z do glTF.
        assert_eq!(direcao_gltf([0.6, 0.0, 0.8]), [0.6, 0.8, 0.0]);
        assert_eq!(direcao_gltf([0.0, 1.0, 0.0]), [0.0, 0.0, -1.0]);
    }

    #[test]
    fn rgbe_arredonda_e_sobe_o_expoente_quando_chega_a_256() {
        // 1,99 · 128 = 254,7: arredonda para 255, sem subir o expoente.
        assert_eq!(rgbe([0.0, 0.0, 1.99]), [0, 0, 255, 129]);
        // 1,999 · 128 = 255,9: arredondaria para 256, então o expoente sobe e a mantissa é 128.
        assert_eq!(rgbe([0.0, 0.0, 1.999]), [0, 0, 128, 130]);
    }
}
