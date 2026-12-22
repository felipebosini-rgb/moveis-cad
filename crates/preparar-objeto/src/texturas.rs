//! Texturas do objeto: o que o programa desenha, lado máximo e formato de saída.
//!
//! Só o mapa de cor (`textura_cor_base`) chega ao programa: o GLB que sai leva só as texturas de cor
//! dos materiais usados (ver `escrita_glb.rs`). Por isso a redução só mexe nelas.
//!
//! Transparência: o programa desenha só cor opaca (o Realista recusa cor com alfa, e não recorta por alfa).
//! Então [`planejar`] decide, por textura:
//! - alfa irrelevante (material OPAQUE, ou alfa quase total): achata para JPEG, e isso vai ao laudo;
//! - alfa que recorta (MASK/BLEND com pixels de alfa baixo): recusa, até o renderizador ter recorte;
//! - material MASK ou BLEND com textura sem alfa: suspeito (a folha pode sair como retângulo); só passa com
//!   `--conferido "motivo"`, que vai ao laudo.

use std::sync::Arc;

use image::{DynamicImage, ExtendedColorType, GenericImageView, ImageEncoder, ImageFormat};
use importador::Cena;

use crate::alfa::ModoDeAlfa;

/// Qualidade do JPEG da saída (1 a 100). Fixa: a mesma entrada dá o mesmo arquivo.
pub const QUALIDADE_JPEG: u8 = 90;

/// Alfa mínimo de uma textura para ser "quase total": sem recorte visível, ela achata sem recusa.
pub const ALFA_QUASE_TOTAL: u8 = 250;

/// Uma imagem antes e depois da redução.
#[derive(Debug, Clone, PartialEq)]
pub struct Reduzida {
    /// Os bytes da saída (os da entrada se a imagem não mudou).
    pub bytes: Vec<u8>,
    /// Tamanho antes e depois, em pixels.
    pub antes: (u32, u32),
    pub depois: (u32, u32),
    /// Tinha transparência de verdade (algum pixel com alfa abaixo de 255).
    pub transparente: bool,
    /// Formato do arquivo de entrada: "PNG", "JPEG" ou "outro".
    pub formato_antes: &'static str,
    /// Se a imagem foi redimensionada ou recodificada.
    pub mudou: bool,
}

/// O que se decidiu para uma textura de cor usada: se o alfa é achatado, e por quê.
#[derive(Debug, Clone, PartialEq)]
pub struct Plano {
    pub indice: usize,
    pub nome: String,
    /// Os `alphaMode` dos materiais que usam esta textura (sem repetição).
    pub modos: Vec<&'static str>,
    /// Tem pixel com alfa abaixo de 255: o alfa sai (achatado para JPEG).
    pub achatar: bool,
    /// Menor alfa da imagem (255 se não tem alfa).
    pub alfa_minimo: u8,
}

/// Resultado do planejamento das texturas: as decisões e os materiais suspeitos.
#[derive(Debug, Clone, PartialEq)]
pub struct Planejamento {
    pub planos: Vec<Plano>,
    /// Materiais MASK ou BLEND com textura sem alfa, em texto: passam só com `--conferido`.
    pub suspeitos: Vec<String>,
}

/// Uma textura do cena já reduzida, com o que o laudo precisa.
#[derive(Debug, Clone, PartialEq)]
pub struct Trocada {
    pub indice: usize,
    pub nome: String,
    pub reduzida: Reduzida,
    pub modos: Vec<&'static str>,
}

/// Índices (em `cena.texturas`) das texturas de cor usadas por algum material, sem repetição e em ordem.
pub fn usadas(cena: &Cena) -> Vec<usize> {
    let mut indices: Vec<usize> = cena
        .materiais
        .iter()
        .filter_map(|m| m.textura_cor_base)
        .filter(|&t| {
            cena.texturas
                .get(t)
                .and_then(|x| x.bytes.as_deref())
                .is_some_and(|b| !b.is_empty())
        })
        .collect();
    indices.sort_unstable();
    indices.dedup();
    indices
}

/// Nome legível de uma textura para o laudo.
pub fn nome_da_textura(cena: &Cena, indice: usize) -> String {
    cena.texturas
        .get(indice)
        .and_then(|t| t.nome.clone().or_else(|| t.arquivo.clone()))
        .unwrap_or_else(|| format!("textura {indice}"))
}

/// Nome do material para o laudo e as mensagens (ou o índice, se ele não tem nome).
fn nome_do_material(material: &importador::cena::Material, indice: usize) -> String {
    material
        .nome
        .clone()
        .unwrap_or_else(|| format!("material {indice}"))
}

/// Se a imagem tem transparência de verdade: canal de alfa e algum pixel abaixo de 255.
pub fn tem_transparencia(imagem: &DynamicImage) -> bool {
    imagem.color().has_alpha() && imagem.to_rgba8().pixels().any(|p| p[3] < 255)
}

/// Menor alfa da imagem (255 se não tem canal de alfa).
pub fn alfa_minimo(imagem: &DynamicImage) -> u8 {
    if !imagem.color().has_alpha() {
        return 255;
    }
    imagem
        .to_rgba8()
        .pixels()
        .map(|p| p[3])
        .min()
        .unwrap_or(255)
}

/// Decide, por textura de cor usada, se o alfa sai, e junta os materiais suspeitos. Recusa o alfa que recorta,
/// e o material que pede textura de cor quando ela não veio.
///
/// Material sem textura, com `alphaMode` MASK ou BLEND e opacidade abaixo de 1, sem a marca de vidro do programa
/// (`vidro`), também é suspeito: é o vidro que sairia como painel opaco.
pub fn planejar(cena: &Cena, modos: &[ModoDeAlfa]) -> Result<Planejamento, String> {
    for (m, material) in cena.materiais.iter().enumerate() {
        let Some(indice) = material.textura_cor_base else {
            continue;
        };
        let veio = cena
            .texturas
            .get(indice)
            .and_then(|t| t.bytes.as_deref())
            .is_some_and(|b| !b.is_empty());
        if !veio {
            return Err(format!(
                "o material \"{}\" pede a textura \"{}\", e ela não veio no arquivo: a pasta das texturas falta, ou o arquivo não a traz",
                nome_do_material(material, m),
                nome_da_textura(cena, indice)
            ));
        }
    }
    let mut planos = Vec::new();
    let mut suspeitos = Vec::new();
    for (m, material) in cena.materiais.iter().enumerate() {
        let modo = modos.get(m).copied().unwrap_or(ModoDeAlfa::Opaco);
        if material.textura_cor_base.is_none()
            && modo != ModoDeAlfa::Opaco
            && material.opacidade < 1.0
            && !material.vidro
        {
            suspeitos.push(format!(
                "\"{}\" ({}) com opacidade {} e sem a marca de vidro do programa",
                nome_do_material(material, m),
                modo.nome(),
                format!("{:.2}", material.opacidade).replace('.', ",")
            ));
        }
    }
    for indice in usadas(cena) {
        let nome = nome_da_textura(cena, indice);
        let bytes = cena.texturas[indice].bytes.as_deref().unwrap_or(&[]);
        let imagem = image::load_from_memory(bytes)
            .map_err(|e| format!("textura \"{nome}\": imagem não lida: {e}"))?;
        let transparente = tem_transparencia(&imagem);
        let alfa_minimo_da_imagem = alfa_minimo(&imagem);
        let mut usada_por: Vec<(usize, ModoDeAlfa)> = Vec::new();
        for (m, material) in cena.materiais.iter().enumerate() {
            if material.textura_cor_base != Some(indice) {
                continue;
            }
            let modo = modos.get(m).copied().unwrap_or(ModoDeAlfa::Opaco);
            usada_por.push((m, modo));
            if modo == ModoDeAlfa::Opaco {
                continue;
            }
            let nome_material = nome_do_material(material, m);
            if !transparente {
                suspeitos.push(format!(
                    "\"{nome_material}\" ({}) com a textura \"{nome}\" sem alfa",
                    modo.nome()
                ));
            } else if alfa_minimo_da_imagem < ALFA_QUASE_TOTAL {
                return Err(format!(
                    "textura \"{nome}\" tem alfa que recorta (pixel com alfa {alfa_minimo_da_imagem}) no material \"{nome_material}\" ({}): o programa ainda não recorta, então a folha sairia como retângulo; o objeto fica fora ou é tratado à mão",
                    modo.nome()
                ));
            }
        }
        let mut modos_texto: Vec<&'static str> = usada_por.iter().map(|(_, m)| m.nome()).collect();
        modos_texto.sort_unstable();
        modos_texto.dedup();
        planos.push(Plano {
            indice,
            nome,
            modos: modos_texto,
            achatar: transparente,
            alfa_minimo: alfa_minimo_da_imagem,
        });
    }
    Ok(Planejamento { planos, suspeitos })
}

/// Reduz uma imagem para o lado máximo `lado_max`, sem ampliar, e grava JPEG (RGB, sem alfa).
///
/// Imagem JPEG já dentro do limite e sem alfa a sair volta com os mesmos bytes. PNG (mesmo opaco e dentro do
/// limite) vira JPEG, e o laudo diz. Com `achatar` falso e alfa de verdade, recusa: o programa não recorta.
pub fn reduzir_imagem(bytes: &[u8], lado_max: u32, achatar: bool) -> Result<Reduzida, String> {
    let imagem = image::load_from_memory(bytes).map_err(|e| format!("imagem não lida: {e}"))?;
    let (largura, altura) = imagem.dimensions();
    let transparente = tem_transparencia(&imagem);
    if transparente && !achatar {
        return Err("a imagem tem alfa que recorta e não foi achatada".to_owned());
    }
    let formato_antes = match image::guess_format(bytes) {
        Ok(ImageFormat::Png) => "PNG",
        Ok(ImageFormat::Jpeg) => "JPEG",
        _ => "outro",
    };
    let maior = largura.max(altura);
    let redimensiona = lado_max > 0 && maior > lado_max;
    if !redimensiona && formato_antes == "JPEG" && !achatar {
        return Ok(Reduzida {
            bytes: bytes.to_vec(),
            antes: (largura, altura),
            depois: (largura, altura),
            transparente,
            formato_antes,
            mudou: false,
        });
    }
    let (nova_largura, nova_altura) = if redimensiona {
        let fator = f64::from(lado_max) / f64::from(maior);
        (
            ((f64::from(largura) * fator).round() as u32).max(1),
            ((f64::from(altura) * fator).round() as u32).max(1),
        )
    } else {
        (largura, altura)
    };
    let preparada = if redimensiona {
        imagem.resize_exact(
            nova_largura,
            nova_altura,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        imagem
    };
    Ok(Reduzida {
        bytes: codificar_jpeg(&preparada.to_rgb8())?,
        antes: (largura, altura),
        depois: (nova_largura, nova_altura),
        transparente,
        formato_antes,
        mudou: true,
    })
}

fn codificar_jpeg(imagem: &image::RgbImage) -> Result<Vec<u8>, String> {
    let mut saida = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut saida, QUALIDADE_JPEG)
        .write_image(
            imagem.as_raw(),
            imagem.width(),
            imagem.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("JPEG não gravado: {e}"))?;
    Ok(saida)
}

/// Reduz as texturas planejadas, a partir de `original` (sempre dos bytes de origem, nunca de uma redução
/// anterior). Devolve a cena com as texturas trocadas e o que mudou em cada uma.
pub fn reduzir_no(
    original: &Cena,
    lado_max: u32,
    planos: &[Plano],
) -> Result<(Cena, Vec<Trocada>), String> {
    let mut cena = original.clone();
    let mut trocadas = Vec::new();
    for plano in planos {
        let indice = plano.indice;
        let bytes = original.texturas[indice].bytes.as_deref().unwrap_or(&[]);
        let reduzida = reduzir_imagem(bytes, lado_max, plano.achatar)
            .map_err(|e| format!("textura \"{}\": {e}", plano.nome))?;
        if reduzida.mudou {
            cena.texturas[indice].bytes = Some(Arc::from(reduzida.bytes.as_slice()));
        }
        trocadas.push(Trocada {
            indice,
            nome: plano.nome.clone(),
            reduzida,
            modos: plano.modos.clone(),
        });
    }
    Ok((cena, trocadas))
}

/// A imagem final de uma textura, do jeito que o desenho do programa a lê (a mesma regra de cor).
pub fn conferir_desenho(bytes: &[u8]) -> Result<(), String> {
    vista3d::realista::texturas::imagem::decodificar(bytes)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
