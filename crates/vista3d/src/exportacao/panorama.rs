//! A foto 360° em JPG: o PNG do render (equirretangular, largura igual ao dobro da altura) vira JPEG com a
//! marca XMP `GPano` que o Google Fotos e o Facebook leem para abrir a imagem girando.

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, RgbImage};

/// Qualidade do JPEG da foto 360° (de 1 a 100).
pub const QUALIDADE: u8 = 90;

/// Cabeçalho do segmento XMP (APP1): `http://ns.adobe.com/xap/1.0/` mais um byte zero.
const CABECALHO_XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// Por que a foto 360° não saiu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoPanorama {
    /// O PNG não pôde ser lido.
    Png(String),
    /// A imagem não pôde virar JPEG.
    Jpeg(String),
    /// A largura não é o dobro da altura, ou a altura é zero.
    Proporcao { largura: u32, altura: u32 },
}

impl std::fmt::Display for ErroDoPanorama {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Png(motivo) => write!(f, "a foto 360° não pôde ser lida ({motivo})"),
            Self::Jpeg(motivo) => write!(f, "a foto 360° não virou JPEG ({motivo})"),
            Self::Proporcao { largura, altura } => write!(
                f,
                "a foto 360° precisa ter a largura o dobro da altura, e saiu {largura} × {altura}"
            ),
        }
    }
}

impl std::error::Error for ErroDoPanorama {}

/// Lê o PNG do render e confere que é equirretangular (a largura é o dobro da altura).
pub(super) fn abrir_png_360(png: &[u8]) -> Result<RgbImage, ErroDoPanorama> {
    let imagem = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|erro| ErroDoPanorama::Png(erro.to_string()))?
        .into_rgb8();
    let (largura, altura) = imagem.dimensions();
    if altura == 0 || u64::from(largura) != 2 * u64::from(altura) {
        return Err(ErroDoPanorama::Proporcao { largura, altura });
    }
    Ok(imagem)
}

/// Converte o PNG do render (equirretangular) em JPEG com a marca de foto 360°.
pub fn jpeg_da_foto_360(png: &[u8]) -> Result<Vec<u8>, ErroDoPanorama> {
    let imagem = abrir_png_360(png)?;
    let (largura, altura) = imagem.dimensions();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, QUALIDADE)
        .encode(imagem.as_raw(), largura, altura, ExtendedColorType::Rgb8)
        .map_err(|erro| ErroDoPanorama::Jpeg(erro.to_string()))?;
    Ok(inserir_marca(jpeg, &marca_xmp(largura, altura)))
}

/// A marca `GPano` como segmento APP1 (`FF E1`, tamanho, cabeçalho e texto XMP).
// Um JPG comum não diz que é uma esfera: é esta marca que avisa o programa que a largura são 360° e a altura, 180°.
fn marca_xmp(largura: u32, altura: u32) -> Vec<u8> {
    let texto = texto_xmp(largura, altura);
    // O tamanho conta os dois bytes dele, o cabeçalho e o texto; o texto tem menos de 1 KB, então cabe em 2 bytes.
    let tamanho: u16 = (2 + CABECALHO_XMP.len() + texto.len())
        .try_into()
        .expect("o texto XMP cabe num segmento");
    let mut marca = vec![0xFF, 0xE1];
    marca.extend_from_slice(&tamanho.to_be_bytes());
    marca.extend_from_slice(CABECALHO_XMP);
    marca.extend_from_slice(texto.as_bytes());
    marca
}

/// O texto XMP com a largura e a altura da imagem (os quatro números de `GPano` são os dois pares).
fn texto_xmp(largura: u32, altura: u32) -> String {
    format!(
        "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:GPano=\"http://ns.google.com/photos/1.0/panorama/\"><GPano:UsePanoramaViewer>True</GPano:UsePanoramaViewer><GPano:ProjectionType>equirectangular</GPano:ProjectionType><GPano:CroppedAreaImageWidthPixels>{largura}</GPano:CroppedAreaImageWidthPixels><GPano:CroppedAreaImageHeightPixels>{altura}</GPano:CroppedAreaImageHeightPixels><GPano:FullPanoWidthPixels>{largura}</GPano:FullPanoWidthPixels><GPano:FullPanoHeightPixels>{altura}</GPano:FullPanoHeightPixels><GPano:CroppedAreaLeftPixels>0</GPano:CroppedAreaLeftPixels><GPano:CroppedAreaTopPixels>0</GPano:CroppedAreaTopPixels></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"r\"?>"
    )
}

/// Põe `marca` no JPEG logo depois do APP0 (JFIF) que o codificador grava; sem APP0, logo depois do SOI.
fn inserir_marca(jpeg: Vec<u8>, marca: &[u8]) -> Vec<u8> {
    let depois = fim_do_app0(&jpeg);
    let mut saida = Vec::with_capacity(jpeg.len() + marca.len());
    saida.extend_from_slice(&jpeg[..depois]);
    saida.extend_from_slice(marca);
    saida.extend_from_slice(&jpeg[depois..]);
    saida
}

/// Onde acaba o APP0 logo depois do SOI (`FF D8`): 4 + tamanho (o tamanho conta os próprios 2 bytes). Sem APP0,
/// é 2, o fim do SOI.
fn fim_do_app0(jpeg: &[u8]) -> usize {
    if jpeg.len() >= 6 && jpeg[2..4] == [0xFF, 0xE0] {
        let tamanho = u16::from_be_bytes([jpeg[4], jpeg[5]]) as usize;
        return (4 + tamanho).min(jpeg.len());
    }
    2
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::exportacao::png::{FormatoPng, codificar_png};

    /// PNG de `largura` × `altura`, metade esquerda vermelha e metade direita azul (sRGB de 8 bits).
    fn png_vermelho_e_azul(largura: u32, altura: u32) -> Vec<u8> {
        let mut dados = Vec::with_capacity((largura * altura * 3) as usize);
        for _ in 0..altura {
            for x in 0..largura {
                dados.extend_from_slice(if x < largura / 2 {
                    &[255, 0, 0]
                } else {
                    &[0, 0, 255]
                });
            }
        }
        codificar_png(largura, altura, &dados, FormatoPng::Rgb8Srgb, &[]).expect("codifica o PNG")
    }

    /// Lê os marcadores do começo até o SOS: (marcador, posição). Falha se algum segmento estiver quebrado.
    fn marcadores_ate_o_sos(jpeg: &[u8]) -> Vec<(u8, usize)> {
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "começa pelo SOI");
        let mut marcadores = Vec::new();
        let mut pos = 2;
        loop {
            assert_eq!(jpeg[pos], 0xFF, "marcador esperado na posição {pos}");
            let marcador = jpeg[pos + 1];
            marcadores.push((marcador, pos));
            if marcador == 0xDA {
                return marcadores;
            }
            let tamanho = u16::from_be_bytes([jpeg[pos + 2], jpeg[pos + 3]]) as usize;
            assert!(
                tamanho >= 2,
                "segmento {marcador:02X} com tamanho {tamanho}"
            );
            assert!(
                pos + 2 + tamanho <= jpeg.len(),
                "segmento {marcador:02X} passa do fim do arquivo"
            );
            pos += 2 + tamanho;
        }
    }

    /// O valor de `<GPano:nome>valor</GPano:nome>` no texto XMP.
    fn valor_gpano(texto: &str, nome: &str) -> String {
        let abre = format!("<GPano:{nome}>");
        let inicio = texto.find(&abre).expect("a tag existe") + abre.len();
        let fim = texto[inicio..].find('<').expect("a tag fecha") + inicio;
        texto[inicio..fim].to_owned()
    }

    #[test]
    fn png_64_por_32_vira_jpeg_de_mesmo_tamanho_e_cores_certas() {
        let jpeg = jpeg_da_foto_360(&png_vermelho_e_azul(64, 32)).expect("converte");
        let lido = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
            .expect("o JPEG reabre")
            .to_rgb8();
        assert_eq!(lido.dimensions(), (64, 32));
        // Longe da emenda (x = 32), o JPEG mantém a cor com até 12 de diferença por canal.
        let perto = |x: u32, alvo: [u8; 3]| {
            let p = lido.get_pixel(x, 16).0;
            for canal in 0..3 {
                let diferenca = (i32::from(p[canal]) - i32::from(alvo[canal])).abs();
                assert!(diferenca <= 12, "pixel {x}: {p:?} longe de {alvo:?}");
            }
        };
        perto(8, [255, 0, 0]);
        perto(56, [0, 0, 255]);
    }

    #[test]
    fn a_marca_vem_logo_depois_do_jfif_com_tamanho_e_numeros_certos() {
        let jpeg = jpeg_da_foto_360(&png_vermelho_e_azul(64, 32)).expect("converte");
        let marcadores = marcadores_ate_o_sos(&jpeg);
        let ordem: Vec<u8> = marcadores.iter().map(|m| m.0).collect();
        assert_eq!(ordem[0], 0xE0, "o APP0 (JFIF) do codificador vem primeiro");
        assert_eq!(ordem[1], 0xE1, "a marca APP1 vem logo depois do APP0");
        let posicao_da_marca = marcadores[1].1;
        assert_eq!(&jpeg[posicao_da_marca..posicao_da_marca + 2], &[0xFF, 0xE1]);
        let tamanho =
            u16::from_be_bytes([jpeg[posicao_da_marca + 2], jpeg[posicao_da_marca + 3]]) as usize;
        let inicio_do_texto = posicao_da_marca + 4 + CABECALHO_XMP.len();
        let fim = posicao_da_marca + 2 + tamanho;
        assert_eq!(
            &jpeg[posicao_da_marca + 4..inicio_do_texto],
            CABECALHO_XMP,
            "cabeçalho XMP"
        );
        let texto = std::str::from_utf8(&jpeg[inicio_do_texto..fim]).expect("XMP em UTF-8");
        assert!(texto.contains("<GPano:ProjectionType>equirectangular</GPano:ProjectionType>"));
        assert!(
            texto.contains("\u{FEFF}"),
            "a marca de ordem de bytes do XMP"
        );
        assert_eq!(valor_gpano(texto, "CroppedAreaImageWidthPixels"), "64");
        assert_eq!(valor_gpano(texto, "CroppedAreaImageHeightPixels"), "32");
        assert_eq!(valor_gpano(texto, "FullPanoWidthPixels"), "64");
        assert_eq!(valor_gpano(texto, "FullPanoHeightPixels"), "32");
        assert!(
            !jpeg.windows(b"Axiordos".len()).any(|w| w == b"Axiordos"),
            "o arquivo não leva o nome do programa"
        );
    }

    #[test]
    fn sem_app0_a_marca_vai_logo_depois_do_soi() {
        // Um JPEG sem JFIF: SOI, depois um DQT qualquer. A marca tem de ficar logo depois do SOI.
        let sem_jfif = vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x02];
        let marca = marca_xmp(64, 32);
        let unido = inserir_marca(sem_jfif.clone(), &marca);
        assert_eq!(&unido[..2], &[0xFF, 0xD8]);
        assert_eq!(&unido[2..2 + marca.len()], marca.as_slice());
        assert_eq!(&unido[2 + marca.len()..], &sem_jfif[2..]);
    }

    #[test]
    fn a_varredura_dos_marcadores_chega_ao_sos_sem_segmento_quebrado() {
        let jpeg = jpeg_da_foto_360(&png_vermelho_e_azul(128, 64)).expect("converte");
        let marcadores = marcadores_ate_o_sos(&jpeg);
        assert_eq!(marcadores.last().map(|m| m.0), Some(0xDA), "chega ao SOS");
        assert!(marcadores.iter().any(|m| m.0 == 0xE1), "tem a marca APP1");
    }

    #[test]
    fn largura_que_nao_e_o_dobro_da_altura_da_erro() {
        let erro = jpeg_da_foto_360(&png_vermelho_e_azul(64, 33)).expect_err("64 × 33 não é 2:1");
        assert_eq!(
            erro,
            ErroDoPanorama::Proporcao {
                largura: 64,
                altura: 33
            }
        );
    }

    #[test]
    fn png_estragado_da_erro_sem_panico() {
        let png = png_vermelho_e_azul(64, 32);
        let cortado = &png[..png.len() / 2];
        assert!(matches!(
            jpeg_da_foto_360(cortado),
            Err(ErroDoPanorama::Png(_))
        ));
        assert!(matches!(
            jpeg_da_foto_360(b"isto nao e um png"),
            Err(ErroDoPanorama::Png(_))
        ));
    }
}
