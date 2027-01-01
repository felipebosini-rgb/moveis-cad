//! A foto 360° como um arquivo `.html` que gira com o dedo no celular, sem internet e **sem JavaScript**. O PNG do
//! render (equirretangular) vira seis faces de cubo, cada uma um JPEG embutido em `data:`; o HTML é o modelo
//! `panorama.html`, em que a rolagem do próprio navegador faz o giro. O mouse no computador ganha um trecho de script
//! à parte, no próprio modelo.

use std::f64::consts::PI;

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, Rgb, RgbImage};

use super::panorama::{ErroDoPanorama, abrir_png_360};

/// Lado de cada face do cubo, em px. No meio da face, 4096 px em 360° dão 652 px por radiano, e a face precisa de
/// 2 × 652 = 1304 px; 1280 não perde nitidez visível.
const LADO_DA_FACE: u32 = 1280;

/// Qualidade do JPEG de cada face (de 1 a 100).
const QUALIDADE_DA_FACE: u8 = 85;

/// O modelo do HTML, com as marcas `@@f@@ @@d@@ @@t@@ @@e@@ @@c@@ @@b@@`, `@@media@@` e `@@titulo@@`.
const MODELO: &str = include_str!("panorama.html");

/// A marca que todo .html desta foto traz nos primeiros 512 bytes: é como a gravação reconhece um .html que é dela.
pub const MARCA_DA_PAGINA: &str = "<meta name=\"generator\" content=\"foto-360\">";

/// As seis faces do cubo. Cada uma tem a direção de cada ponto dela: `a` vai de -1 (esquerda) a 1 (direita) e `b`, de
/// -1 (em cima) a 1 (embaixo), com z para a frente.
#[derive(Clone, Copy)]
enum Face {
    /// Frente: `(a, b, 1)`.
    F,
    /// Direita: `(1, b, -a)`.
    D,
    /// Trás: `(-a, b, -1)`.
    T,
    /// Esquerda: `(-1, b, a)`.
    E,
    /// Teto: `(a, -1, b)`.
    C,
    /// Chão: `(a, 1, -b)`.
    B,
}

/// O HTML da foto 360°: o PNG do render (equirretangular) vira seis faces em JPEG embutidas, a cor média da imagem
/// cobre a fresta entre as faces, e o título entra escapado (vazio vira "Foto 360°").
pub fn html_da_foto_360(png: &[u8], titulo: &str) -> Result<String, ErroDoPanorama> {
    let equirretangular = abrir_png_360(png)?;
    let mut html = MODELO.to_string();
    let faces = [
        ("e", Face::E),
        ("f", Face::F),
        ("d", Face::D),
        ("t", Face::T),
        ("c", Face::C),
        ("b", Face::B),
    ];
    for (marca, face) in faces {
        let jpeg = jpeg_da_face(&face_rgb(&equirretangular, face))?;
        let dados = format!("data:image/jpeg;base64,{}", base64(&jpeg));
        html = html.replace(&format!("@@{marca}@@"), &dados);
    }
    html = html.replace("@@media@@", &cor_media(&equirretangular));
    // Por último: um título com "@@f@@" não pode ser trocado pela face.
    Ok(html.replace("@@titulo@@", &escapar(titulo_ou_padrao(titulo))))
}

/// O título do HTML: vazio ou só espaços vira "Foto 360°".
fn titulo_ou_padrao(titulo: &str) -> &str {
    if titulo.trim().is_empty() {
        "Foto 360°"
    } else {
        titulo
    }
}

/// Escapa o texto para HTML: `&` primeiro (um caractere por vez, então não escapa duas vezes), depois `<`, `>`, `"` e `'`.
fn escapar(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for caractere in texto.chars() {
        match caractere {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            '\'' => saida.push_str("&#39;"),
            outro => saida.push(outro),
        }
    }
    saida
}

/// A direção de um ponto da face, com `a` e `b` de -1 a 1 (ver [`Face`]).
fn direcao(face: Face, a: f64, b: f64) -> [f64; 3] {
    match face {
        Face::F => [a, b, 1.0],
        Face::D => [1.0, b, -a],
        Face::T => [-a, b, -1.0],
        Face::E => [-1.0, b, a],
        Face::C => [a, -1.0, b],
        Face::B => [a, 1.0, -b],
    }
}

/// Uma face do cubo a partir da imagem equirretangular. Para cada pixel da face, o centro dele (`(i + 0,5)/N*2 - 1`)
/// vira uma direção; a longitude `u` e a latitude `v` dessa direção dizem onde amostrar a imagem.
fn face_rgb(equirretangular: &RgbImage, face: Face) -> RgbImage {
    let mut saida = RgbImage::new(LADO_DA_FACE, LADO_DA_FACE);
    for j in 0..LADO_DA_FACE {
        for i in 0..LADO_DA_FACE {
            let a = (f64::from(i) + 0.5) / f64::from(LADO_DA_FACE) * 2.0 - 1.0;
            let b = (f64::from(j) + 0.5) / f64::from(LADO_DA_FACE) * 2.0 - 1.0;
            let [x, y, z] = direcao(face, a, b);
            let u = x.atan2(z) / (2.0 * PI) + 0.5;
            let v = y.atan2(x.hypot(z)) / PI + 0.5;
            let cor = amostra(equirretangular, u, v);
            saida.put_pixel(
                i,
                j,
                Rgb(cor.map(|canal| (canal + 0.5).clamp(0.0, 255.0) as u8)),
            );
        }
    }
    saida
}

/// Amostra bilinear com `u` e `v` de 0 a 1. A largura é circular (a coluna antes da 0 é a última); a altura é presa
/// nas bordas (o topo e o chão não passam do limite).
fn amostra(imagem: &RgbImage, u: f64, v: f64) -> [f64; 3] {
    let (largura, altura) = imagem.dimensions();
    let px = u * f64::from(largura) - 0.5;
    let py = (v * f64::from(altura) - 0.5).clamp(0.0, f64::from(altura - 1));
    let (x_base, y_base) = (px.floor(), py.floor());
    let (fx, fy) = (px - x_base, py - y_base);
    let x0 = (x_base as i64).rem_euclid(i64::from(largura)) as u32;
    let x1 = (x0 + 1) % largura;
    let y0 = y_base as u32;
    let y1 = (y0 + 1).min(altura - 1);
    let linha = |y: u32| -> [f64; 3] {
        let esquerda = imagem.get_pixel(x0, y).0.map(f64::from);
        let direita = imagem.get_pixel(x1, y).0.map(f64::from);
        std::array::from_fn(|k| esquerda[k] * (1.0 - fx) + direita[k] * fx)
    };
    let (topo, base) = (linha(y0), linha(y1));
    std::array::from_fn(|k| topo[k] * (1.0 - fy) + base[k] * fy)
}

/// A cor média da imagem em `#rrggbb` (a média inteira de cada canal).
fn cor_media(imagem: &RgbImage) -> String {
    let mut somas = [0u64; 3];
    for pixel in imagem.pixels() {
        for (soma, canal) in somas.iter_mut().zip(pixel.0) {
            *soma += u64::from(canal);
        }
    }
    let total = u64::from(imagem.width()) * u64::from(imagem.height());
    format!(
        "#{:02x}{:02x}{:02x}",
        somas[0] / total,
        somas[1] / total,
        somas[2] / total
    )
}

/// Codifica a face em JPEG.
fn jpeg_da_face(face: &RgbImage) -> Result<Vec<u8>, ErroDoPanorama> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, QUALIDADE_DA_FACE)
        .encode(
            face.as_raw(),
            LADO_DA_FACE,
            LADO_DA_FACE,
            ExtendedColorType::Rgb8,
        )
        .map_err(|erro| ErroDoPanorama::Jpeg(erro.to_string()))?;
    Ok(jpeg)
}

/// Base64 padrão (RFC 4648), com `=` no fim.
fn base64(dados: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut saida = String::with_capacity(dados.len().div_ceil(3) * 4);
    for bloco in dados.chunks(3) {
        let b1 = u32::from(bloco.get(1).copied().unwrap_or(0));
        let b2 = u32::from(bloco.get(2).copied().unwrap_or(0));
        let trio = (u32::from(bloco[0]) << 16) | (b1 << 8) | b2;
        for k in 0..4 {
            if k <= bloco.len() {
                let indice = (trio >> (18 - 6 * k)) & 63;
                saida.push(char::from(ALFABETO[indice as usize]));
            } else {
                saida.push('=');
            }
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::exportacao::panorama::jpeg_da_foto_360;
    use crate::exportacao::png::{FormatoPng, codificar_png};

    /// Uma imagem de `largura` × `altura` com a cor de cada pixel dada por `cor`.
    fn imagem(largura: u32, altura: u32, cor: impl Fn(u32, u32) -> [u8; 3]) -> RgbImage {
        let mut saida = RgbImage::new(largura, altura);
        for y in 0..altura {
            for x in 0..largura {
                saida.put_pixel(x, y, Rgb(cor(x, y)));
            }
        }
        saida
    }

    /// O PNG da imagem dada.
    fn png(imagem: &RgbImage) -> Vec<u8> {
        codificar_png(
            imagem.width(),
            imagem.height(),
            imagem.as_raw(),
            FormatoPng::Rgb8Srgb,
            &[],
        )
        .expect("codifica o PNG")
    }

    /// As regiões de teste, 512 × 256: teto branco para v < 0,2 (80% do topo das faces altas, 0,25); chão preto
    /// para v > 0,8; e, na faixa do meio, quatro quadrantes de longitude: -90 vermelho, 0 verde, 90 azul e 180
    /// amarelo.
    fn regioes(x: u32, y: u32) -> [u8; 3] {
        let v = (f64::from(y) + 0.5) / 256.0;
        let u = (f64::from(x) + 0.5) / 512.0;
        if v < 0.2 {
            [255, 255, 255]
        } else if v > 0.8 {
            [0, 0, 0]
        } else if u < 0.125 || u >= 0.875 {
            [255, 255, 0]
        } else if u < 0.375 {
            [255, 0, 0]
        } else if u < 0.625 {
            [0, 255, 0]
        } else {
            [0, 0, 255]
        }
    }

    /// Um degradê suave, com seno em u e em v.
    fn degrade(x: u32, y: u32) -> [u8; 3] {
        let u = (f64::from(x) + 0.5) / 512.0;
        let v = (f64::from(y) + 0.5) / 256.0;
        let r = 128.0 + 100.0 * (2.0 * PI * u).sin() * (PI * v).sin();
        let g = 128.0 + 100.0 * (2.0 * PI * u).cos() * (PI * v).sin();
        let b = 128.0 + 100.0 * (PI * v).sin();
        [r, g, b].map(|canal| canal.round() as u8)
    }

    #[test]
    fn base64_segue_a_rfc_4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[251, 255, 191]), "+/+/");
    }

    #[test]
    fn escapar_troca_os_cinco_caracteres_uma_vez_so() {
        assert_eq!(
            escapar("a & <b> \"c\" 'd' &amp;"),
            "a &amp; &lt;b&gt; &quot;c&quot; &#39;d&#39; &amp;amp;"
        );
    }

    #[test]
    fn titulo_vazio_ou_so_espacos_vira_foto_360() {
        assert_eq!(titulo_ou_padrao(""), "Foto 360°");
        assert_eq!(titulo_ou_padrao("   "), "Foto 360°");
        assert_eq!(titulo_ou_padrao("Casa"), "Casa");
    }

    #[test]
    fn cor_media_e_a_media_inteira_de_cada_canal() {
        let meio = imagem(
            2,
            1,
            |x, _| if x == 0 { [0, 0, 0] } else { [255, 255, 255] },
        );
        assert_eq!(cor_media(&meio), "#7f7f7f");
    }

    #[test]
    fn o_centro_de_cada_face_tem_a_cor_da_regiao_dela() {
        let equiretangular = imagem(512, 256, regioes);
        let centro = LADO_DA_FACE / 2;
        let casos: [(Face, [u8; 3]); 6] = [
            (Face::F, [0, 255, 0]),
            (Face::D, [0, 0, 255]),
            (Face::T, [255, 255, 0]),
            (Face::E, [255, 0, 0]),
            (Face::C, [255, 255, 255]),
            (Face::B, [0, 0, 0]),
        ];
        for (face, esperado) in casos {
            let cor = face_rgb(&equiretangular, face).get_pixel(centro, centro).0;
            for k in 0..3 {
                let diferenca = i32::from(cor[k]) - i32::from(esperado[k]);
                assert!(
                    diferenca.abs() <= 2,
                    "o centro da face tem {cor:?}, e devia ter {esperado:?}"
                );
            }
        }
    }

    /// A maior diferença por canal entre dois pixels de uma emenda.
    fn maior_diferenca(p: &Rgb<u8>, q: &Rgb<u8>) -> i32 {
        (0..3)
            .map(|k| (i32::from(p.0[k]) - i32::from(q.0[k])).abs())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn as_emendas_das_faces_batem_num_degrade_suave() {
        let equiretangular = imagem(512, 256, degrade);
        let f = face_rgb(&equiretangular, Face::F);
        let d = face_rgb(&equiretangular, Face::D);
        let t = face_rgb(&equiretangular, Face::T);
        let e = face_rgb(&equiretangular, Face::E);
        let c = face_rgb(&equiretangular, Face::C);
        let b = face_rgb(&equiretangular, Face::B);
        let ultimo = LADO_DA_FACE - 1;
        // Colunas: a última de uma face contra a primeira da vizinha, linha a linha.
        let colunas = [(&f, &d), (&d, &t), (&t, &e), (&e, &f)];
        for (esquerda, direita) in colunas {
            for j in 0..LADO_DA_FACE {
                let diferenca =
                    maior_diferenca(esquerda.get_pixel(ultimo, j), direita.get_pixel(0, j));
                assert!(
                    diferenca <= 3,
                    "emenda de colunas na linha {j}: {diferenca}"
                );
            }
        }
        // Linhas: a primeira de f contra a última de c, e a última de f contra a primeira de b.
        for i in 0..LADO_DA_FACE {
            let acima = maior_diferenca(f.get_pixel(i, 0), c.get_pixel(i, ultimo));
            assert!(acima <= 3, "emenda de f com c na coluna {i}: {acima}");
            let abaixo = maior_diferenca(f.get_pixel(i, ultimo), b.get_pixel(i, 0));
            assert!(abaixo <= 3, "emenda de f com b na coluna {i}: {abaixo}");
        }
    }

    #[test]
    fn o_html_traz_o_titulo_escapado_e_as_seis_faces() {
        let equiretangular = imagem(512, 256, regioes);
        let titulo = "Casa <b> & \"Ana\" @@f@@";
        let html = html_da_foto_360(&png(&equiretangular), titulo).expect("gera o HTML");
        let escapado = "Casa &lt;b&gt; &amp; &quot;Ana&quot; @@f@@";
        assert!(
            html.contains(&format!("<title>{escapado}</title>")),
            "{html}"
        );
        assert!(
            html.contains(&format!("<div class=\"aviso cima\">{escapado}</div>")),
            "{html}"
        );
        // Tirado o título (que pode ter "@@f@@" de propósito), não sobra marca trocável.
        assert!(!html.replace(escapado, "").contains("@@"), "sobrou marca");
        assert_eq!(html.matches("data:image/jpeg;base64,").count(), 6);
        assert!(!html.contains("http://") && !html.contains("https://"));
    }

    #[test]
    fn png_invalido_e_proporcao_errada_devolvem_os_erros_do_jpeg() {
        let ruim = b"isto nao e um png";
        assert_eq!(
            html_da_foto_360(ruim, "x").unwrap_err(),
            jpeg_da_foto_360(ruim).unwrap_err()
        );
        let quadrada = png(&imagem(300, 200, |_, _| [1, 2, 3]));
        assert_eq!(
            html_da_foto_360(&quadrada, "x").unwrap_err(),
            ErroDoPanorama::Proporcao {
                largura: 300,
                altura: 200
            }
        );
        assert_eq!(
            html_da_foto_360(&quadrada, "x").unwrap_err(),
            jpeg_da_foto_360(&quadrada).unwrap_err()
        );
    }

    #[test]
    fn cada_face_vai_no_seu_lugar_e_o_fundo_e_a_cor_media() {
        let equiretangular = imagem(512, 256, regioes);
        let html = html_da_foto_360(&png(&equiretangular), "Casa").expect("gera o HTML");
        let dado = |face: Face| {
            let jpeg = jpeg_da_face(&face_rgb(&equiretangular, face)).expect("codifica a face");
            format!("data:image/jpeg;base64,{}", base64(&jpeg))
        };
        let laterais = [
            ("e", Face::E),
            ("f", Face::F),
            ("d", Face::D),
            ("t", Face::T),
        ];
        let altas = [("alto c", Face::C), ("alto b", Face::B)];
        for (classe, face) in laterais.into_iter().chain(altas) {
            let esperado = format!("class=\"{classe}\" src=\"{}\"", dado(face));
            assert!(
                html.contains(&esperado),
                "a face «{classe}» não está no lugar dela"
            );
        }
        let media = cor_media(&equiretangular);
        assert!(
            html.contains(&format!("background:{media};")),
            "a cor média {media} não está no fundo"
        );
    }

    #[test]
    fn titulo_so_de_espacos_sai_como_foto_360_no_html() {
        let html = html_da_foto_360(&png(&imagem(512, 256, regioes)), "   ").expect("gera o HTML");
        assert!(html.contains("<title>Foto 360°</title>"), "{html}");
    }

    #[test]
    fn o_modelo_traz_a_marca_da_pagina_nos_primeiros_512_bytes() {
        let inicio = &MODELO.as_bytes()[..512];
        assert!(
            inicio
                .windows(MARCA_DA_PAGINA.len())
                .any(|janela| janela == MARCA_DA_PAGINA.as_bytes()),
            "a marca não está nos primeiros 512 bytes"
        );
    }
}
