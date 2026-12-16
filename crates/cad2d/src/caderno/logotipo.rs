//! O logotipo do escritório no carimbo de arquitetura (PR 9b, item B). O caminho vem de Dados do
//! escritório (fora do projeto). O logotipo sai na célula reservada do bloco `AX-CARIMBO-ARQ` de cada
//! prancha desse bloco, com a proporção dele, como imagem embutida no PDF. No DXF a célula continua
//! sendo o retângulo: o DXF desta versão não tem entidade de imagem.
//!
//! Arquivo que não existe, não é PNG/JPEG ou passa dos limites não é erro: `carregar_logotipo` devolve
//! `Err` com a razão, e quem chama deixa a célula vazia e avisa.

use std::path::Path;

use modelo::{Id, ModeloDoCarimbo, Prancha, Projeto};

use crate::prancha::carimbo::{
    LARGURA_DO_CARIMBO_ARQUITETURA, NOME_DO_BLOCO_ARQUITETURA, retangulo_do_logotipo_arquitetura,
};
use crate::saida::pdf::ImagemDaPagina;

/// O lado maior do logotipo embutido, em pixels (a imagem é reduzida antes, com a proporção).
pub const LADO_MAXIMO_DO_LOGOTIPO_PX: u32 = 600;

/// Limite do arquivo lido: lado de até 10 000 px e 256 MB de memória para decodificar. Um arquivo
/// maior que isso é recusado com aviso (não derruba o programa).
const LADO_MAXIMO_DA_ENTRADA_PX: u32 = 10_000;
const MEMORIA_MAXIMA_DA_ENTRADA: u64 = 256 * 1024 * 1024;

/// Um logotipo lido e reduzido: RGB de 8 bits, sem alfa (a transparência vai sobre branco), por
/// linha de cima para baixo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagemDoLogotipo {
    pub largura_px: u32,
    pub altura_px: u32,
    pub rgb: Vec<u8>,
}

/// Lê o logotipo de `caminho` (PNG ou JPEG), reduz o lado maior a [`LADO_MAXIMO_DO_LOGOTIPO_PX`] e
/// tira o alfa sobre branco.
///
/// # Erros
///
/// Arquivo inexistente, ilegível, que não é PNG nem JPEG, maior que o limite de entrada ou vazio.
pub fn carregar_logotipo(caminho: &Path) -> Result<ImagemDoLogotipo, String> {
    let nome = caminho.display();
    let mut leitor = image::ImageReader::open(caminho)
        .and_then(|l| l.with_guessed_format())
        .map_err(|e| format!("o logotipo «{nome}» não pôde ser aberto: {e}"))?;
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(LADO_MAXIMO_DA_ENTRADA_PX);
    limites.max_image_height = Some(LADO_MAXIMO_DA_ENTRADA_PX);
    limites.max_alloc = Some(MEMORIA_MAXIMA_DA_ENTRADA);
    leitor.limits(limites);
    let imagem = leitor
        .decode()
        .map_err(|e| format!("o logotipo «{nome}» não é um PNG ou JPEG legível: {e}"))?;
    let imagem = if imagem.width().max(imagem.height()) > LADO_MAXIMO_DO_LOGOTIPO_PX {
        imagem.thumbnail(LADO_MAXIMO_DO_LOGOTIPO_PX, LADO_MAXIMO_DO_LOGOTIPO_PX)
    } else {
        imagem
    };
    let rgba = imagem.to_rgba8();
    let (largura_px, altura_px) = rgba.dimensions();
    if largura_px == 0 || altura_px == 0 {
        return Err(format!("o logotipo «{nome}» está vazio"));
    }
    let mut rgb = Vec::with_capacity(largura_px as usize * altura_px as usize * 3);
    for px in rgba.pixels() {
        let a = u32::from(px.0[3]);
        for &c in &px.0[..3] {
            // Sobre fundo branco: cor * alfa + branco * (1 - alfa), arredondado.
            let v = (u32::from(c) * a + 255 * (255 - a) + 127) / 255;
            rgb.push(v as u8);
        }
    }
    Ok(ImagemDoLogotipo {
        largura_px,
        altura_px,
        rgb,
    })
}

/// A caixa do logotipo no papel da prancha (mm, `x0, y0, x1, y1`): a célula reservada do carimbo de
/// arquitetura, com a proporção da imagem (`largura_px` por `altura_px`) e centrada nela. `None` se a
/// prancha não tem o carimbo de arquitetura (o da empresa, o padrão antigo ou um bloco editado).
pub fn caixa_do_logotipo_no_papel(
    prancha: &Prancha,
    largura_px: u32,
    altura_px: u32,
) -> Option<[f64; 4]> {
    let ModeloDoCarimbo::Bloco { nome } = &prancha.carimbo.modelo else {
        return None;
    };
    if nome != NOME_DO_BLOCO_ARQUITETURA || largura_px == 0 || altura_px == 0 {
        return None;
    }
    // O bloco entra com o canto inferior esquerdo em (x1 - largura, y0), na escala 1 (ver o carimbo).
    let [_, y0, x1, _] = prancha.area_util();
    let [rx0, ry0, rx1, ry1] = retangulo_do_logotipo_arquitetura();
    let (cw, ch) = (rx1 - rx0, ry1 - ry0);
    let (lw_px, lh_px) = (f64::from(largura_px), f64::from(altura_px));
    let escala = (cw / lw_px).min(ch / lh_px);
    let (lw, lh) = (lw_px * escala, lh_px * escala);
    let cx = x1 - LARGURA_DO_CARIMBO_ARQUITETURA + (rx0 + rx1) / 2.0;
    let cy = y0 + (ry0 + ry1) / 2.0;
    Some([cx - lw / 2.0, cy - lh / 2.0, cx + lw / 2.0, cy + lh / 2.0])
}

/// O logotipo de cada prancha da lista, na mesma ordem: uma imagem para cada prancha com o carimbo
/// de arquitetura, nenhuma para as outras. Para o PDF (ver `gerar_pdf_com_imagens`).
pub fn imagens_do_logotipo(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
    logotipo: &ImagemDoLogotipo,
) -> Vec<Vec<ImagemDaPagina>> {
    pranchas
        .iter()
        .map(|id| {
            projeto
                .obter(*id)
                .and_then(|p| {
                    caixa_do_logotipo_no_papel(p, logotipo.largura_px, logotipo.altura_px)
                })
                .map(|caixa| {
                    vec![ImagemDaPagina {
                        caixa,
                        largura_px: logotipo.largura_px,
                        altura_px: logotipo.altura_px,
                        rgb: logotipo.rgb.clone(),
                    }]
                })
                .unwrap_or_default()
        })
        .collect()
}
