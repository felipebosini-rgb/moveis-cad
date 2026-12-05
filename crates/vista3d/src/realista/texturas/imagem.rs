//! Imagens do catálogo (foto da chapa, PNG ou JPEG): decodificação **defensiva** e redução.
//!
//! O arquivo é dado não confiável: o decodificador roda com limites (lado e memória), qualquer
//! falha vira um [`ErroImagem`] (nunca pânico) e o chamador cai na cor do material e avisa. A
//! imagem decodificada é reduzida a no máximo [`LADO_MAXIMO_IMAGEM`] no maior lado.

use std::fmt;
use std::io::Cursor;

use super::mips::{linear_para_srgb8, srgb8_para_linear};

/// Maior lado guardado de uma imagem do catálogo (depois da redução).
pub const LADO_MAXIMO_IMAGEM: u32 = 2048;
/// Maior lado que o decodificador aceita ler (uma foto de chapa em 8K cabe; mais que isso é um
/// arquivo estranho e é recusado antes de alocar).
pub const LADO_MAXIMO_LIDO: u32 = 8192;
/// Memória máxima que o decodificador pode alocar.
pub const MEMORIA_MAXIMA_LIDA: u64 = 384 * 1024 * 1024;

/// Imagem RGBA8 (sRGB).
#[derive(Clone, Debug, PartialEq)]
pub struct ImagemRgba8 {
    pub largura: u32,
    pub altura: u32,
    pub dados: Vec<u8>,
}

/// Por que uma imagem não pôde ser usada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroImagem {
    /// Não é PNG nem JPEG legível (ou está truncada).
    Ilegivel(String),
    /// Maior que os limites de leitura.
    GrandeDemais { largura: u32, altura: u32 },
    /// Sem pixels.
    Vazia,
}

impl fmt::Display for ErroImagem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ilegivel(m) => write!(f, "imagem ilegível: {m}"),
            Self::GrandeDemais { largura, altura } => write!(
                f,
                "imagem grande demais ({largura} x {altura}; o máximo é {LADO_MAXIMO_LIDO} de lado)"
            ),
            Self::Vazia => f.write_str("imagem sem pixels"),
        }
    }
}

impl std::error::Error for ErroImagem {}

/// Decodifica PNG ou JPEG e reduz para no máximo [`LADO_MAXIMO_IMAGEM`] no maior lado.
pub fn decodificar(bytes: &[u8]) -> Result<ImagemRgba8, ErroImagem> {
    if bytes.is_empty() {
        return Err(ErroImagem::Vazia);
    }
    let mut leitor = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ErroImagem::Ilegivel(e.to_string()))?;
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(LADO_MAXIMO_LIDO);
    limites.max_image_height = Some(LADO_MAXIMO_LIDO);
    limites.max_alloc = Some(MEMORIA_MAXIMA_LIDA);
    leitor.limits(limites);
    // Só PNG e JPEG (as `features` ligadas); outro formato dá erro aqui.
    let img = leitor.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => ErroImagem::GrandeDemais {
            largura: 0,
            altura: 0,
        },
        outro => ErroImagem::Ilegivel(outro.to_string()),
    })?;
    let rgba = img.to_rgba8();
    let (largura, altura) = rgba.dimensions();
    if largura == 0 || altura == 0 {
        return Err(ErroImagem::Vazia);
    }
    let imagem = ImagemRgba8 {
        largura,
        altura,
        dados: rgba.into_raw(),
    };
    Ok(reduzida_para(&imagem, LADO_MAXIMO_IMAGEM))
}

/// Pesos de uma dimensão: para cada destino, `(índice inicial na origem, pesos)`.
fn pesos(origem: u32, destino: u32) -> Vec<(u32, Vec<f32>)> {
    let razao = origem as f32 / destino as f32;
    (0..destino)
        .map(|d| {
            if razao > 1.0 {
                // Redução: média por área (caixa), com peso fracionário nas pontas.
                let (a, b) = (d as f32 * razao, (d + 1) as f32 * razao);
                let (i0, i1) = (a.floor() as u32, (b.ceil() as u32).min(origem));
                let w: Vec<f32> = (i0..i1.max(i0 + 1))
                    .map(|i| ((i + 1) as f32).min(b) - (i as f32).max(a))
                    .map(|v| v.max(0.0))
                    .collect();
                let soma: f32 = w.iter().sum::<f32>().max(1e-9);
                (i0, w.iter().map(|v| v / soma).collect())
            } else {
                // Ampliação: bilinear no centro do texel.
                let c = (d as f32 + 0.5) * razao - 0.5;
                let i0 = c.floor().clamp(0.0, (origem - 1) as f32) as u32;
                let i1 = (i0 + 1).min(origem - 1);
                let t = (c - i0 as f32).clamp(0.0, 1.0);
                if i1 == i0 {
                    (i0, vec![1.0])
                } else {
                    (i0, vec![1.0 - t, t])
                }
            }
        })
        .collect()
}

/// Reamostra para `largura × altura` (média por área ao reduzir, bilinear ao ampliar), **em luz
/// linear**. O alfa é média simples.
pub fn reamostrar(origem: &ImagemRgba8, largura: u32, altura: u32) -> ImagemRgba8 {
    let (largura, altura) = (largura.max(1), altura.max(1));
    if origem.largura == largura && origem.altura == altura {
        return origem.clone();
    }
    let (sw, sh) = (origem.largura as usize, origem.altura as usize);
    let (dw, dh) = (largura as usize, altura as usize);
    let (px, py) = (pesos(origem.largura, largura), pesos(origem.altura, altura));
    // Passe horizontal: sh linhas × dw colunas, f32 por canal (linear; alfa direto).
    let mut meio = vec![0.0f32; sh * dw * 4];
    for y in 0..sh {
        for (x, (i0, w)) in px.iter().enumerate() {
            let mut acc = [0.0f32; 4];
            for (k, peso) in w.iter().enumerate() {
                let i = (y * sw + *i0 as usize + k) * 4;
                for (c, a) in acc.iter_mut().enumerate().take(3) {
                    *a += srgb8_para_linear(origem.dados[i + c]) * peso;
                }
                acc[3] += f32::from(origem.dados[i + 3]) * peso;
            }
            meio[(y * dw + x) * 4..(y * dw + x) * 4 + 4].copy_from_slice(&acc);
        }
    }
    let mut dados = vec![0u8; dw * dh * 4];
    for (y, (j0, w)) in py.iter().enumerate() {
        for x in 0..dw {
            let mut acc = [0.0f32; 4];
            for (k, peso) in w.iter().enumerate() {
                let i = ((*j0 as usize + k) * dw + x) * 4;
                for c in 0..4 {
                    acc[c] += meio[i + c] * peso;
                }
            }
            let o = (y * dw + x) * 4;
            for c in 0..3 {
                dados[o + c] = linear_para_srgb8(acc[c]);
            }
            dados[o + 3] = (acc[3] + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    ImagemRgba8 {
        largura,
        altura,
        dados,
    }
}

/// A imagem reduzida para que o maior lado não passe de `maximo` (mantém a proporção); se já
/// cabe, devolve uma cópia.
pub fn reduzida_para(imagem: &ImagemRgba8, maximo: u32) -> ImagemRgba8 {
    let maior = imagem.largura.max(imagem.altura);
    if maior <= maximo {
        return imagem.clone();
    }
    let f = maximo as f32 / maior as f32;
    let l = ((imagem.largura as f32 * f).round() as u32).clamp(1, maximo);
    let a = ((imagem.altura as f32 * f).round() as u32).clamp(1, maximo);
    reamostrar(imagem, l, a)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn png_de(largura: u32, altura: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut img = image::RgbaImage::new(largura, altura);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba(f(x, y));
        }
        let mut saida = Cursor::new(Vec::new());
        img.write_to(&mut saida, image::ImageFormat::Png).unwrap();
        saida.into_inner()
    }

    #[test]
    fn decodifica_um_png_e_devolve_os_pixels() {
        let png = png_de(4, 2, |x, y| [x as u8 * 60, y as u8 * 100, 7, 255]);
        let i = decodificar(&png).unwrap();
        assert_eq!((i.largura, i.altura), (4, 2));
        assert_eq!(&i.dados[..4], &[0, 0, 7, 255]);
        assert_eq!(&i.dados[(4 + 3) * 4..(4 + 3) * 4 + 4], &[180, 100, 7, 255]);
    }

    #[test]
    fn arquivo_ruim_vira_erro_sem_panico() {
        assert_eq!(decodificar(&[]), Err(ErroImagem::Vazia));
        assert!(matches!(
            decodificar(b"isto nao e uma imagem"),
            Err(ErroImagem::Ilegivel(_))
        ));
        // Cabeçalho PNG válido seguido de lixo: truncado.
        let mut png = png_de(8, 8, |_, _| [1, 2, 3, 255]);
        png.truncate(png.len() / 2);
        assert!(decodificar(&png).is_err());
        // Bytes aleatórios (determinísticos) depois da assinatura do PNG e do JPEG.
        for assinatura in [&b"\x89PNG\r\n\x1a\n"[..], &b"\xff\xd8\xff\xe0"[..]] {
            let mut v = assinatura.to_vec();
            v.extend((0..500u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8));
            assert!(decodificar(&v).is_err());
        }
    }

    #[test]
    fn imagem_enorme_e_recusada_antes_de_alocar() {
        // Um PNG de 20000 x 20000 pixels (cabeçalho só): passa de 8192 de lado. Gera pequeno:
        // cor única comprime a quase nada, mas a decodificação teria 1,6 GB.
        let png = png_de(20_000, 20, |_, _| [9, 9, 9, 255]);
        // 20000 x 20 passa do limite de largura.
        assert!(matches!(
            decodificar(&png),
            Err(ErroImagem::GrandeDemais { .. })
        ));
    }

    #[test]
    fn a_reducao_mantem_a_proporcao_e_a_media_em_luz() {
        // Xadrez preto e branco 4 x 4 reduzido para 2 x 2: cada bloco 2x2 vira cinza de luz 0,5
        // (188 em sRGB), e não 128.
        let img = ImagemRgba8 {
            largura: 4,
            altura: 4,
            dados: (0..16)
                .flat_map(|i| {
                    let (x, y) = (i % 4, i / 4);
                    let v = if (x + y) % 2 == 0 { 0 } else { 255 };
                    [v, v, v, 255]
                })
                .collect(),
        };
        let r = reamostrar(&img, 2, 2);
        assert_eq!((r.largura, r.altura), (2, 2));
        assert!(
            r.dados.chunks(4).all(|p| p[0] == 188 && p[3] == 255),
            "{r:?}"
        );
        // reduzida_para respeita a proporção.
        let grande = ImagemRgba8 {
            largura: 4096,
            altura: 1024,
            dados: vec![200; 4096 * 1024 * 4],
        };
        let r = reduzida_para(&grande, 2048);
        assert_eq!((r.largura, r.altura), (2048, 512));
        assert!(r.dados.iter().all(|v| *v == 200));
        // Imagem que já cabe não muda.
        assert_eq!(reduzida_para(&img, 2048), img);
    }

    #[test]
    fn a_ampliacao_e_bilinear() {
        let img = ImagemRgba8 {
            largura: 2,
            altura: 1,
            dados: vec![0, 0, 0, 255, 255, 255, 255, 255],
        };
        let r = reamostrar(&img, 4, 1);
        let v: Vec<u8> = r.dados.chunks(4).map(|p| p[0]).collect();
        // Cresce da esquerda para a direita, sem saltos para fora.
        assert!(v.windows(2).all(|w| w[0] <= w[1]), "{v:?}");
        assert_eq!(v[0], 0);
        assert_eq!(v[3], 255);
    }
}
