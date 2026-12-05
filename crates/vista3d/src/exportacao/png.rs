//! Gravação de PNG com a crate `image` (a dependência aprovada), mais os pedaços que ela não faz:
//! **texto** (tEXt/iTXt) e a marca **sRGB**, inseridos como blocos (chunks) logo depois do IHDR.
//!
//! O PNG sai **determinístico**: mesmos pixels e mesmos textos dão os mesmos bytes (o codificador
//! da `image` não usa relógio nem aleatório, e nenhum bloco de data é gravado; quem chama pode pôr
//! a data, a hora e o que quiser nos textos). Cores de 8 bits (RGB) e de 16 bits (cinza, para a
//! profundidade).

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};

use super::ErroExportacao;

/// O nome do programa que vai no texto "Software" de todo PNG.
pub const PROGRAMA: &str = "Axiordos Arq (vista3d)";

/// Os textos que todo PNG leva, antes dos do chamador: `Software` com o programa e a versão do
/// pacote (nada de data nem hora: o `vista3d` não lê o relógio).
pub fn textos_padrao() -> Vec<(String, String)> {
    vec![(
        "Software".to_string(),
        format!("{PROGRAMA} {}", env!("CARGO_PKG_VERSION")),
    )]
}

/// Tipo de imagem que o codificador sabe gravar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatoPng {
    /// 3 bytes por pixel, sRGB (a marca `sRGB` é gravada).
    Rgb8Srgb,
    /// 3 bytes por pixel, dados (ids, normais): sem marca de cor.
    Rgb8Dados,
    /// 1 byte por pixel, dados (máscara, contornos).
    Cinza8,
    /// 2 bytes por pixel (`u16` nativo na entrada, grande-endiano no arquivo), dados.
    Cinza16,
}

impl FormatoPng {
    fn cor(self) -> ExtendedColorType {
        match self {
            FormatoPng::Rgb8Srgb | FormatoPng::Rgb8Dados => ExtendedColorType::Rgb8,
            FormatoPng::Cinza8 => ExtendedColorType::L8,
            FormatoPng::Cinza16 => ExtendedColorType::L16,
        }
    }

    fn bytes_por_pixel(self) -> usize {
        match self {
            FormatoPng::Rgb8Srgb | FormatoPng::Rgb8Dados => 3,
            FormatoPng::Cinza8 => 1,
            FormatoPng::Cinza16 => 2,
        }
    }
}

/// Codifica um PNG. `dados` tem `largura × altura × bytes por pixel` bytes (para `Cinza16`, `u16`
/// em ordem nativa da máquina, como `bytemuck::cast_slice` dá). `textos` são pares
/// (palavra-chave, valor); a palavra-chave tem 1 a 79 caracteres Latin-1 imprimíveis.
pub fn codificar_png(
    largura: u32,
    altura: u32,
    dados: &[u8],
    formato: FormatoPng,
    textos: &[(String, String)],
) -> Result<Vec<u8>, ErroExportacao> {
    let esperado = largura as usize * altura as usize * formato.bytes_por_pixel();
    if largura == 0 || altura == 0 || dados.len() != esperado {
        return Err(ErroExportacao::Png(format!(
            "dados com {} bytes para uma imagem de {largura} x {altura} ({esperado} esperados)",
            dados.len()
        )));
    }
    let mut bruto = Vec::with_capacity(esperado / 3 + 1024);
    // Rápida: o 4K em RGB tem 25 MB; a compressão "Default" custa o dobro do tempo por ~10 % menos.
    PngEncoder::new_with_quality(&mut bruto, CompressionType::Fast, FilterType::Adaptive)
        .write_image(dados, largura, altura, formato.cor())
        .map_err(|e| ErroExportacao::Png(e.to_string()))?;
    let mut extras = Vec::new();
    if formato == FormatoPng::Rgb8Srgb {
        // Intenção de renderização 0 (perceptual): "os pixels são sRGB".
        bloco(&mut extras, *b"sRGB", &[0]);
    }
    for (chave, valor) in textos {
        texto(&mut extras, chave, valor)?;
    }
    // O IHDR é o primeiro bloco: 8 bytes da assinatura + 4 (tamanho) + 4 (tipo) + 13 + 4 (CRC).
    const FIM_DO_IHDR: usize = 8 + 4 + 4 + 13 + 4;
    if bruto.len() < FIM_DO_IHDR || &bruto[12..16] != b"IHDR" {
        return Err(ErroExportacao::Png("PNG sem IHDR".to_string()));
    }
    let mut saida = Vec::with_capacity(bruto.len() + extras.len());
    saida.extend_from_slice(&bruto[..FIM_DO_IHDR]);
    saida.extend_from_slice(&extras);
    saida.extend_from_slice(&bruto[FIM_DO_IHDR..]);
    Ok(saida)
}

/// Acrescenta um bloco PNG (tamanho, tipo, dados, CRC).
fn bloco(saida: &mut Vec<u8>, tipo: [u8; 4], dados: &[u8]) {
    saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
    let inicio = saida.len();
    saida.extend_from_slice(&tipo);
    saida.extend_from_slice(dados);
    let crc = crc32(&saida[inicio..]);
    saida.extend_from_slice(&crc.to_be_bytes());
}

/// Um texto: `tEXt` se cabe em Latin-1, `iTXt` (UTF-8, sem compressão) se não.
fn texto(saida: &mut Vec<u8>, chave: &str, valor: &str) -> Result<(), ErroExportacao> {
    let chave_ok = !chave.is_empty()
        && chave.chars().count() <= 79
        && chave.chars().all(|c| (' '..='~').contains(&c))
        && !chave.starts_with(' ')
        && !chave.ends_with(' ');
    if !chave_ok {
        return Err(ErroExportacao::Png(format!(
            "palavra-chave de texto inválida: {chave:?}"
        )));
    }
    // A especificação do PNG proíbe o NUL no texto (tEXt e iTXt): o valor com NUL é recusado, em
    // vez de gravar um arquivo que outros leitores cortam ou rejeitam.
    if valor.contains('\0') {
        return Err(ErroExportacao::Png(format!(
            "o texto de {chave:?} tem o caractere nulo (NUL), que o PNG não permite"
        )));
    }
    let latin1 = valor.chars().all(|c| (c as u32) <= 0xFF);
    let mut dados = Vec::with_capacity(chave.len() + valor.len() + 8);
    dados.extend_from_slice(chave.as_bytes());
    dados.push(0);
    if latin1 {
        dados.extend(valor.chars().map(|c| c as u32 as u8));
        bloco(saida, *b"tEXt", &dados);
    } else {
        // Sem compressão (0), método 0, etiqueta de idioma "pt", palavra-chave traduzida vazia.
        dados.extend_from_slice(&[0, 0]);
        dados.extend_from_slice(b"pt");
        dados.extend_from_slice(&[0, 0]);
        dados.extend_from_slice(valor.as_bytes());
        bloco(saida, *b"iTXt", &dados);
    }
    Ok(())
}

/// CRC-32 (o do PNG e do zip), bit a bit: o custo é desprezível perto dos blocos de texto.
pub fn crc32(dados: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in dados {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Os textos de um PNG (tEXt e iTXt sem compressão), na ordem do arquivo. Serve aos testes e a
/// quem quiser conferir o que foi gravado; ignora blocos comprimidos (`zTXt`).
pub fn ler_textos(png: &[u8]) -> Vec<(String, String)> {
    let mut saida = Vec::new();
    let mut i = 8;
    while i + 12 <= png.len() {
        let tam = u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) as usize;
        let tipo = &png[i + 4..i + 8];
        let Some(dados) = png.get(i + 8..i + 8 + tam) else {
            break;
        };
        let (chave, resto) = match dados.iter().position(|&b| b == 0) {
            Some(p) => (&dados[..p], &dados[p + 1..]),
            None => (dados, &dados[dados.len()..]),
        };
        let chave = String::from_utf8_lossy(chave).into_owned();
        if tipo == b"tEXt" {
            saida.push((chave, resto.iter().map(|&b| b as char).collect()));
        } else if tipo == b"iTXt" && resto.len() >= 2 && resto[0] == 0 {
            // Depois de compressão e método: etiqueta de idioma, palavra traduzida, texto.
            let r = &resto[2..];
            let fim_idioma = r.iter().position(|&b| b == 0).unwrap_or(0);
            let r = &r[(fim_idioma + 1).min(r.len())..];
            let fim_trad = r.iter().position(|&b| b == 0).unwrap_or(0);
            let r = &r[(fim_trad + 1).min(r.len())..];
            saida.push((chave, String::from_utf8_lossy(r).into_owned()));
        }
        i += 12 + tam;
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    fn decodificar(png: &[u8]) -> image::DynamicImage {
        image::load_from_memory_with_format(png, image::ImageFormat::Png).expect("PNG válido")
    }

    #[test]
    fn crc32_confere_com_o_valor_conhecido() {
        // O CRC-32 de "123456789" é 0xCBF43926 (verificação padrão).
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // O CRC do bloco IEND de todo PNG.
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn rgb8_volta_igual_com_texto_e_a_marca_srgb() {
        let dados: Vec<u8> = (0..4 * 3 * 3).map(|i| (i * 7) as u8).collect();
        let textos = vec![
            ("Software".to_string(), "Axiordos".to_string()),
            ("Description".to_string(), "Cozinha".to_string()),
            ("Comment".to_string(), "Móvel de 18 mm".to_string()),
            ("Title".to_string(), "Cozinha — vista \u{2603}".to_string()),
        ];
        let png = codificar_png(4, 3, &dados, FormatoPng::Rgb8Srgb, &textos).unwrap();
        let img = decodificar(&png).to_rgb8();
        assert_eq!(img.dimensions(), (4, 3));
        assert_eq!(img.as_raw(), &dados);
        assert!(png.windows(4).any(|w| w == b"sRGB"));
        assert_eq!(ler_textos(&png), textos);
        // Determinismo: os mesmos dados e textos dão os mesmos bytes.
        assert_eq!(
            png,
            codificar_png(4, 3, &dados, FormatoPng::Rgb8Srgb, &textos).unwrap()
        );
    }

    #[test]
    fn os_dados_nao_levam_a_marca_srgb() {
        let png = codificar_png(2, 2, &[0; 12], FormatoPng::Rgb8Dados, &[]).unwrap();
        assert!(!png.windows(4).any(|w| w == b"sRGB"));
        assert!(ler_textos(&png).is_empty());
    }

    #[test]
    fn cinza16_guarda_os_dezesseis_bits() {
        let valores: Vec<u16> = vec![0, 1, 255, 256, 12345, 65534];
        let png = codificar_png(
            3,
            2,
            bytemuck::cast_slice(&valores),
            FormatoPng::Cinza16,
            &[],
        )
        .unwrap();
        let img = decodificar(&png).to_luma16();
        assert_eq!(img.as_raw(), &valores);
    }

    #[test]
    fn cinza8_volta_igual() {
        let dados = vec![0u8, 128, 255, 7];
        let png = codificar_png(2, 2, &dados, FormatoPng::Cinza8, &[]).unwrap();
        assert_eq!(decodificar(&png).to_luma8().as_raw(), &dados);
    }

    #[test]
    fn tamanho_e_palavras_invalidas_viram_erro() {
        assert!(codificar_png(2, 2, &[0; 11], FormatoPng::Rgb8Srgb, &[]).is_err());
        assert!(codificar_png(0, 2, &[], FormatoPng::Rgb8Srgb, &[]).is_err());
        for chave in [
            "",
            " Software",
            "Software ",
            "Soft\u{e9}ware",
            &"x".repeat(80),
        ] {
            let r = codificar_png(
                1,
                1,
                &[0; 3],
                FormatoPng::Rgb8Srgb,
                &[(chave.to_string(), "v".to_string())],
            );
            assert!(r.is_err(), "{chave:?}");
        }
    }

    #[test]
    fn texto_com_nul_e_recusado_em_text_e_em_itxt() {
        for valor in ["a\0b", "acentuação \0 e emoji 😀"] {
            let r = codificar_png(
                1,
                1,
                &[0; 3],
                FormatoPng::Rgb8Srgb,
                &[("Nota".to_string(), valor.to_string())],
            );
            assert!(r.is_err(), "{valor:?}");
        }
        // Sem NUL, os dois caminhos seguem funcionando.
        for valor in ["a b", "acentuação 😀"] {
            let png = codificar_png(
                1,
                1,
                &[0; 3],
                FormatoPng::Rgb8Srgb,
                &[("Nota".to_string(), valor.to_string())],
            )
            .unwrap();
            assert!(ler_textos(&png).contains(&("Nota".to_string(), valor.to_string())));
        }
    }

    #[test]
    fn o_texto_padrao_traz_o_programa_e_a_versao_sem_data() {
        let t = textos_padrao();
        assert_eq!(t[0].0, "Software");
        assert!(t[0].1.starts_with(PROGRAMA));
        assert!(t[0].1.contains(env!("CARGO_PKG_VERSION")));
    }
}
