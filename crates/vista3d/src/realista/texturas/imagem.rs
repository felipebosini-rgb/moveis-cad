//! Imagens do catálogo (foto da chapa, PNG ou JPEG): decodificação **defensiva** e redução.
//!
//! O arquivo é dado não confiável: o decodificador roda com limites (lado e memória), qualquer
//! falha vira um [`ErroImagem`] (nunca pânico) e o chamador cai na cor do material e avisa. A
//! imagem decodificada é reduzida a no máximo [`LADO_MAXIMO_IMAGEM`] no maior lado.
//!
//! **Pico de memória**: as dimensões são lidas do cabeçalho antes de decodificar (a imagem grande
//! demais é recusada sem alocar) e a redução lê o RGB decodificado **direto**, sem cópia para RGBA,
//! e **linha a linha** (um buffer de uma linha, não um intermediário do tamanho da imagem). Uma
//! foto de 8192 x 8192 pesa só o RGB decodificado (192 MiB) mais a saída de 2048 x 2048 (16 MiB),
//! cerca de 215 MiB, contra ~540 MiB antes.

use std::fmt;
use std::io::Cursor;

use super::mips::{MEDIA_NULA_DE_NORMAL, linear_para_srgb8, srgb8_para_linear};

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
    /// Tem pixels transparentes. O Realista não recorta (a textura é opaca): sem a cor, a
    /// transparência apareceria como retângulo com a cor dos pixels escondidos.
    ComTransparencia,
}

impl fmt::Display for ErroImagem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ilegivel(m) => write!(f, "imagem ilegível: {m}"),
            Self::GrandeDemais { largura, altura } if *largura == 0 || *altura == 0 => write!(
                f,
                "imagem grande demais (o máximo é {LADO_MAXIMO_LIDO} de lado)"
            ),
            Self::GrandeDemais { largura, altura } => write!(
                f,
                "imagem grande demais ({largura} x {altura}; o máximo é {LADO_MAXIMO_LIDO} de lado)"
            ),
            Self::Vazia => f.write_str("imagem sem pixels"),
            Self::ComTransparencia => {
                f.write_str("imagem com transparência, que o Realista não recorta")
            }
        }
    }
}

impl std::error::Error for ErroImagem {}

fn leitor_de(bytes: &[u8]) -> Result<image::ImageReader<Cursor<&[u8]>>, ErroImagem> {
    image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ErroImagem::Ilegivel(e.to_string()))
}

/// As dimensões (largura, altura) de PNG ou JPEG, lidas do cabeçalho, sem decodificar os pixels.
/// Recusa o que a decodificação recusaria pelo tamanho ([`LADO_MAXIMO_LIDO`]).
pub fn dimensoes(bytes: &[u8]) -> Result<(u32, u32), ErroImagem> {
    if bytes.is_empty() {
        return Err(ErroImagem::Vazia);
    }
    let (largura, altura) = leitor_de(bytes)?
        .into_dimensions()
        .map_err(|e| ErroImagem::Ilegivel(e.to_string()))?;
    if largura == 0 || altura == 0 {
        return Err(ErroImagem::Vazia);
    }
    if largura > LADO_MAXIMO_LIDO || altura > LADO_MAXIMO_LIDO {
        return Err(ErroImagem::GrandeDemais { largura, altura });
    }
    Ok((largura, altura))
}

/// Como os canais de uma imagem são médios quando ela é reduzida (ver [`reamostrar_com`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Codificacao {
    /// Cor sRGB: a média é feita em luz linear.
    Cor,
    /// Dado linear (rugosidade, máscara): a média é a dos bytes, sem transferência.
    Dados,
    /// Normal codificada (RGB = vetor × 0,5 + 0,5): a média é a dos vetores, renormalizada.
    Normal,
}

/// Decodifica uma imagem como cor (sRGB), ver [`decodificar_com`].
pub fn decodificar(bytes: &[u8]) -> Result<ImagemRgba8, ErroImagem> {
    decodificar_com(bytes, Codificacao::Cor)
}

/// Decodifica PNG ou JPEG e reduz para no máximo [`LADO_MAXIMO_IMAGEM`] no maior lado, com a média
/// da redução feita como `cod` manda. A regra de transparência (`ComTransparencia`) vale só para a
/// **cor**: o alfa de um mapa (relevo, rugosidade) não é cor e não recusa a imagem.
pub fn decodificar_com(bytes: &[u8], cod: Codificacao) -> Result<ImagemRgba8, ErroImagem> {
    // As dimensões vêm do cabeçalho: a imagem grande demais é recusada antes de decodificar.
    let (largura, altura) = dimensoes(bytes)?;
    let mut leitor = leitor_de(bytes)?;
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(LADO_MAXIMO_LIDO);
    limites.max_image_height = Some(LADO_MAXIMO_LIDO);
    limites.max_alloc = Some(MEMORIA_MAXIMA_LIDA);
    leitor.limits(limites);
    // Só PNG e JPEG (as `features` ligadas); outro formato dá erro aqui.
    let img = leitor.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => ErroImagem::GrandeDemais { largura, altura },
        outro => ErroImagem::Ilegivel(outro.to_string()),
    })?;
    let (largura, altura) = (img.width(), img.height());
    if largura == 0 || altura == 0 {
        return Err(ErroImagem::Vazia);
    }
    let maior = largura.max(altura);
    let f = (LADO_MAXIMO_IMAGEM as f32 / maior as f32).min(1.0);
    let l = ((largura as f32 * f).round() as u32).clamp(1, LADO_MAXIMO_IMAGEM);
    let a = ((altura as f32 * f).round() as u32).clamp(1, LADO_MAXIMO_IMAGEM);
    // RGB e RGBA 8 bits são lidos direto (sem cópia); outros formatos (cinza, 16 bits) passam por
    // uma conversão que só acontece em imagens que já são pequenas ou raras.
    let com_transparencia = |raw: &[u8]| raw.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
    Ok(match img {
        image::DynamicImage::ImageRgb8(i) => {
            reamostrar_de(i.as_raw(), 3, (largura, altura), (l, a), cod)
        }
        image::DynamicImage::ImageRgba8(i) => {
            if cod == Codificacao::Cor && com_transparencia(i.as_raw()) {
                return Err(ErroImagem::ComTransparencia);
            }
            reamostrar_de(i.as_raw(), 4, (largura, altura), (l, a), cod)
        }
        outra => {
            let rgba = outra.to_rgba8();
            if cod == Codificacao::Cor && com_transparencia(rgba.as_raw()) {
                return Err(ErroImagem::ComTransparencia);
            }
            reamostrar_de(rgba.as_raw(), 4, (largura, altura), (l, a), cod)
        }
    })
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

/// Reamostra uma imagem de **cor** para `largura × altura` (média por área ao reduzir, bilinear ao
/// ampliar), **em luz linear**. O alfa é média simples. Para mapas, ver [`reamostrar_com`].
pub fn reamostrar(origem: &ImagemRgba8, largura: u32, altura: u32) -> ImagemRgba8 {
    reamostrar_com(origem, largura, altura, Codificacao::Cor)
}

/// Reamostra para `largura × altura` com a média de `cod`: cor em luz linear; dado linear pela
/// média dos bytes (rugosidade); normal pela média dos vetores, renormalizada. O alfa é sempre a
/// média simples.
pub fn reamostrar_com(
    origem: &ImagemRgba8,
    largura: u32,
    altura: u32,
    cod: Codificacao,
) -> ImagemRgba8 {
    let (largura, altura) = (largura.max(1), altura.max(1));
    if origem.largura == largura && origem.altura == altura {
        return origem.clone();
    }
    reamostrar_de(
        &origem.dados,
        4,
        (origem.largura, origem.altura),
        (largura, altura),
        cod,
    )
}

/// A reamostragem sobre os bytes de uma imagem de 3 (RGB, alfa 255) ou 4 canais. Duas passadas por
/// linha de destino: cada linha da origem é reduzida na horizontal para um buffer de **uma linha**
/// (`largura × 4` floats) e somada, com o peso vertical, na linha de destino; nenhuma cópia da
/// imagem inteira em ponto flutuante. Na saída, a média de cada canal volta a bytes conforme `cod`.
fn reamostrar_de(
    dados: &[u8],
    canais: usize,
    (sw, sh): (u32, u32),
    (dw, dh): (u32, u32),
    cod: Codificacao,
) -> ImagemRgba8 {
    let (sw, sh, dw, dh) = (
        sw as usize,
        sh as usize,
        dw.max(1) as usize,
        dh.max(1) as usize,
    );
    let (px, py) = (pesos(sw as u32, dw as u32), pesos(sh as u32, dh as u32));
    // O valor de um canal de cor no espaço em que a média é feita.
    let entrada = |b: u8| match cod {
        Codificacao::Cor => srgb8_para_linear(b),
        Codificacao::Dados => f32::from(b),
        Codificacao::Normal => f32::from(b) / 255.0 * 2.0 - 1.0,
    };
    let linha_horizontal = |y: usize, saida: &mut [f32]| {
        for (x, (i0, w)) in px.iter().enumerate() {
            let mut acc = [0.0f32; 4];
            for (k, peso) in w.iter().enumerate() {
                let i = (y * sw + *i0 as usize + k) * canais;
                for (c, a) in acc.iter_mut().enumerate().take(3) {
                    *a += entrada(dados[i + c]) * peso;
                }
                acc[3] += if canais == 4 {
                    f32::from(dados[i + 3])
                } else {
                    255.0
                } * peso;
            }
            saida[x * 4..x * 4 + 4].copy_from_slice(&acc);
        }
    };
    let mut saida = vec![0u8; dw * dh * 4];
    let mut linha = vec![0.0f32; dw * 4];
    let mut soma = vec![0.0f32; dw * 4];
    // Cache da última linha da origem reduzida (as linhas das pontas se repetem entre destinos).
    let mut em_cache: Option<usize> = None;
    for (y, (j0, w)) in py.iter().enumerate() {
        soma.iter_mut().for_each(|v| *v = 0.0);
        for (k, peso) in w.iter().enumerate() {
            let fonte = *j0 as usize + k;
            if em_cache != Some(fonte) {
                linha_horizontal(fonte, &mut linha);
                em_cache = Some(fonte);
            }
            for (s, v) in soma.iter_mut().zip(&linha) {
                *s += v * peso;
            }
        }
        for x in 0..dw {
            let o = (y * dw + x) * 4;
            let s = &soma[x * 4..x * 4 + 4];
            match cod {
                Codificacao::Cor => {
                    for c in 0..3 {
                        saida[o + c] = linear_para_srgb8(s[c]);
                    }
                }
                Codificacao::Dados => {
                    for c in 0..3 {
                        saida[o + c] = (s[c] + 0.5).clamp(0.0, 255.0) as u8;
                    }
                }
                Codificacao::Normal => {
                    // Vetores que se anulam (a média é quase zero) viram a normal plana (0, 0, 1),
                    // e não uma inclinada escolhida pelo ruído da conta.
                    let comp = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                    let n = if comp > MEDIA_NULA_DE_NORMAL {
                        [s[0] / comp, s[1] / comp, s[2] / comp]
                    } else {
                        [0.0, 0.0, 1.0]
                    };
                    for c in 0..3 {
                        saida[o + c] = ((n[c] * 0.5 + 0.5) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                    }
                }
            }
            saida[o + 3] = (s[3] + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    ImagemRgba8 {
        largura: dw as u32,
        altura: dh as u32,
        dados: saida,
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
    fn imagem_com_pixel_transparente_nao_vira_textura_opaca() {
        // Opaca (alfa 255 em todo lugar): usa-se como antes.
        let opaca = png_de(4, 4, |_, _| [10, 200, 30, 255]);
        assert!(decodificar(&opaca).is_ok());
        // Um pixel transparente basta para a imagem cair na cor (com aviso, sem retângulo).
        let recorte = png_de(4, 4, |x, _| {
            if x == 0 {
                [0, 0, 0, 0]
            } else {
                [10, 200, 30, 255]
            }
        });
        assert_eq!(
            decodificar(&recorte).unwrap_err(),
            ErroImagem::ComTransparencia
        );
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

    /// Referência simples (e lenta): duas passadas com o intermediário inteiro, como antes.
    fn referencia(origem: &ImagemRgba8, dw: usize, dh: usize) -> Vec<u8> {
        let (sw, sh) = (origem.largura as usize, origem.altura as usize);
        let (px, py) = (pesos(sw as u32, dw as u32), pesos(sh as u32, dh as u32));
        let mut meio = vec![0.0f32; sh * dw * 4];
        for y in 0..sh {
            for (x, (i0, w)) in px.iter().enumerate() {
                for (k, peso) in w.iter().enumerate() {
                    let i = (y * sw + *i0 as usize + k) * 4;
                    for c in 0..3 {
                        meio[(y * dw + x) * 4 + c] += srgb8_para_linear(origem.dados[i + c]) * peso;
                    }
                    meio[(y * dw + x) * 4 + 3] += f32::from(origem.dados[i + 3]) * peso;
                }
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
        dados
    }

    #[test]
    fn a_reducao_por_linhas_da_os_mesmos_bytes_da_referencia_em_duas_passadas() {
        let origem = ImagemRgba8 {
            largura: 97,
            altura: 61,
            dados: (0..97 * 61 * 4)
                .map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 11) as u8)
                .collect(),
        };
        for (dw, dh) in [(32, 20), (48, 61), (97, 7), (130, 90), (97, 61)] {
            let r = reamostrar(&origem, dw as u32, dh as u32);
            assert_eq!(r.dados, referencia(&origem, dw, dh), "{dw} x {dh}");
        }
    }

    #[test]
    fn rgb_e_rgba_dao_o_mesmo_resultado_e_a_imagem_grande_diz_o_tamanho_real() {
        let rgb = {
            let mut img = image::RgbImage::new(40, 30);
            for (x, y, p) in img.enumerate_pixels_mut() {
                *p = image::Rgb([x as u8 * 6, y as u8 * 8, 77]);
            }
            let mut saida = Cursor::new(Vec::new());
            img.write_to(&mut saida, image::ImageFormat::Png).unwrap();
            saida.into_inner()
        };
        let rgba = png_de(40, 30, |x, y| [x as u8 * 6, y as u8 * 8, 77, 255]);
        assert_eq!(decodificar(&rgb).unwrap(), decodificar(&rgba).unwrap());
        // O cabeçalho dá o tamanho real da imagem recusada.
        let grande = png_de(9000, 4, |_, _| [1, 2, 3, 255]);
        assert_eq!(
            decodificar(&grande),
            Err(ErroImagem::GrandeDemais {
                largura: 9000,
                altura: 4
            })
        );
        let msg = decodificar(&grande).unwrap_err().to_string();
        assert!(msg.contains("9000 x 4"), "{msg}");
    }

    /// Medição manual do pico de memória (Linux): `cargo test -p vista3d --release --lib
    /// pico_de_ram -- --ignored --nocapture --test-threads=1`. O primeiro teste grava um JPEG de
    /// 8192 x 8192 em `/tmp`; o segundo (num processo à parte) o decodifica e imprime o pico
    /// (`VmHWM`) do processo, que inclui os 192 MiB do RGB decodificado.
    #[test]
    #[ignore = "medição manual"]
    fn pico_de_ram_1_grava_um_jpeg_de_8k() {
        let mut img = image::RgbImage::new(8192, 8192);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgb([(x / 32) as u8, (y / 32) as u8, ((x ^ y) / 64) as u8]);
        }
        img.save_with_format("/tmp/axiordos-8k.jpg", image::ImageFormat::Jpeg)
            .unwrap();
    }

    #[test]
    #[ignore = "medição manual"]
    fn pico_de_ram_2_decodifica_o_jpeg_de_8k() {
        let bytes = std::fs::read("/tmp/axiordos-8k.jpg").expect("rode o teste 1 antes");
        let t = std::time::Instant::now();
        let i = decodificar(&bytes).unwrap();
        let ms = t.elapsed().as_millis();
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let hwm = status.lines().find(|l| l.starts_with("VmHWM")).unwrap();
        eprintln!("{} x {} em {ms} ms; {hwm}", i.largura, i.altura);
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

    #[test]
    fn a_media_de_dados_e_linear_e_a_de_cor_nao() {
        // 64 e 191 reduzidos a um pixel: média dos bytes 127,5 → 128. Em cor (luz linear) dá 146.
        let par = ImagemRgba8 {
            largura: 2,
            altura: 1,
            dados: vec![64, 64, 64, 255, 191, 191, 191, 255],
        };
        let d = reamostrar_com(&par, 1, 1, Codificacao::Dados);
        assert!((i32::from(d.dados[0]) - 128).abs() <= 1, "{:?}", d.dados);
        assert_eq!(d.dados[3], 255);
        let c = reamostrar(&par, 1, 1);
        assert!((i32::from(c.dados[0]) - 146).abs() <= 1, "{:?}", c.dados);
    }

    #[test]
    fn a_normal_reduzida_e_a_media_dos_vetores_renormalizada() {
        // Xadrez de normais opostas (±0,6 em x, −x em y, z = 0,8) de 64 × 64 para 16 × 16. Cada bloco
        // 4 × 4 tem a média (0, 0, 0,8), que renormalizada é (0, 0, 1): bytes (128, 128, 255). Com
        // a média em luz linear sobre os bytes, a normal saía inclinada ~14 graus.
        let s = 0.6f32;
        let z = (1.0 - s * s).sqrt();
        let cod = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
        let mut dados = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64u32 {
            for x in 0..64u32 {
                let sx = if (x + y) % 2 == 0 { s } else { -s };
                dados.extend([cod(sx), cod(-sx), cod(z), 255]);
            }
        }
        let img = ImagemRgba8 {
            largura: 64,
            altura: 64,
            dados,
        };
        let r = reamostrar_com(&img, 16, 16, Codificacao::Normal);
        assert!(
            r.dados.chunks(4).all(|p| {
                (i32::from(p[0]) - 128).abs() <= 1
                    && (i32::from(p[1]) - 128).abs() <= 1
                    && p[2] >= 254
                    && p[3] == 255
            }),
            "{:?}",
            &r.dados[..8]
        );
    }

    #[test]
    fn a_rugosidade_em_xadrez_0_1_reduzida_da_meio() {
        // Xadrez 0/255 reduzido 4×: 127,5 → 128 (0,5 da rugosidade). Em luz linear daria 0,73.
        let mut dados = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64u32 {
            for x in 0..64u32 {
                let v = if (x + y) % 2 == 0 { 0 } else { 255 };
                dados.extend([v, v, v, 255]);
            }
        }
        let img = ImagemRgba8 {
            largura: 64,
            altura: 64,
            dados,
        };
        let r = reamostrar_com(&img, 16, 16, Codificacao::Dados);
        assert!(
            r.dados
                .chunks(4)
                .all(|p| (i32::from(p[0]) - 128).abs() <= 1),
            "{:?}",
            &r.dados[..8]
        );
    }

    #[test]
    fn decodificar_com_reduz_o_mapa_pela_media_de_dados() {
        // PNG de 4096 × 2 com xadrez 0/255 em x: reduzido a 2048 × 1 (a redução da leitura), cada
        // pixel é 127,5 → 128 como dado. Como cor, o mesmo PNG dá 188 (média em luz linear).
        let png = png_de(4096, 2, |x, _| {
            let v = if x % 2 == 0 { 0 } else { 255 };
            [v, v, v, 255]
        });
        let d = decodificar_com(&png, Codificacao::Dados).unwrap();
        assert_eq!((d.largura, d.altura), (2048, 1));
        assert!(
            d.dados
                .chunks(4)
                .all(|p| (i32::from(p[0]) - 128).abs() <= 1),
            "{:?}",
            &d.dados[..8]
        );
        let c = decodificar(&png).unwrap();
        assert!(
            (i32::from(c.dados[0]) - 188).abs() <= 1,
            "{:?}",
            &c.dados[..4]
        );
    }
}
