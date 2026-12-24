//! O logotipo do escritório no carimbo de arquitetura (PR 9b, item B). O caminho vem de Dados do
//! escritório (fora do projeto). O logotipo sai na célula reservada do bloco `AX-CARIMBO-ARQ` de cada
//! prancha desse bloco, com a proporção dele, como imagem embutida no PDF. No DXF a célula continua
//! sendo o retângulo: o DXF desta versão não tem entidade de imagem.
//!
//! Arquivo que não existe, não é PNG/JPEG ou passa dos limites não é erro: `carregar_logotipo` devolve
//! `Err` com a razão, e quem chama deixa a célula vazia e avisa.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use modelo::{Id, ModeloDoCarimbo, Prancha, Projeto};

use crate::prancha::carimbo::{
    LARGURA_DO_CARIMBO_ARQUITETURA, NOME_DO_BLOCO_ARQUITETURA, retangulo_do_logotipo_arquitetura,
};
use crate::saida::pdf::ImagemDaPagina;

/// O lado maior do logotipo embutido, em pixels (a imagem é reduzida antes, com a proporção).
pub const LADO_MAXIMO_DO_LOGOTIPO_PX: u32 = 600;

/// Limite do arquivo lido (R9 da revisão do PR 144): 4096 px de lado e 64 MB descomprimidos (4 bytes por
/// pixel). Passa disso, o arquivo é recusado com aviso antes de decodificar: as dimensões vêm do cabeçalho.
const LADO_MAXIMO_DA_ENTRADA_PX: u32 = 4096;
const MEMORIA_MAXIMA_DA_ENTRADA: u64 = 64 * 1024 * 1024;

/// A identidade do arquivo do logotipo: caminho, data de modificação e tamanho. Enquanto ela não muda, o
/// logotipo já lido serve de novo (a exportação não decodifica o mesmo arquivo a cada vez).
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChaveDoArquivo {
    caminho: PathBuf,
    modificado: Option<SystemTime>,
    tamanho: u64,
}

/// O último logotipo lido e a chave dele (um só, o do escritório da configuração).
static CACHE: Mutex<Option<(ChaveDoArquivo, ImagemDoLogotipo)>> = Mutex::new(None);

/// Quantas vezes o arquivo foi decodificado (só nos testes: o cache tem de evitar as repetições).
#[cfg(test)]
pub(crate) static DECODIFICACOES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Um logotipo lido e reduzido: RGB de 8 bits, sem alfa (a transparência vai sobre branco), por
/// linha de cima para baixo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagemDoLogotipo {
    pub largura_px: u32,
    pub altura_px: u32,
    pub rgb: Vec<u8>,
}

/// Lê o logotipo de `caminho` (PNG ou JPEG), reduz o lado maior a [`LADO_MAXIMO_DO_LOGOTIPO_PX`] e
/// tira o alfa sobre branco. O resultado fica em cache enquanto o arquivo não muda de caminho, data ou
/// tamanho (R9).
///
/// # Erros
///
/// Arquivo inexistente, ilegível, que não é PNG nem JPEG, grande demais (ver [`pode_decodificar`]) ou
/// vazio.
pub fn carregar_logotipo(caminho: &Path) -> Result<ImagemDoLogotipo, String> {
    let nome = caminho.display();
    let metadados = std::fs::metadata(caminho)
        .map_err(|e| format!("o logotipo «{nome}» não pôde ser aberto: {e}"))?;
    let chave = ChaveDoArquivo {
        caminho: caminho.to_path_buf(),
        modificado: metadados.modified().ok(),
        tamanho: metadados.len(),
    };
    if let Ok(guarda) = CACHE.lock()
        && let Some((chave_guardada, imagem)) = guarda.as_ref()
        && *chave_guardada == chave
    {
        return Ok(imagem.clone());
    }
    let imagem = decodificar_logotipo(caminho)?;
    if let Ok(mut guarda) = CACHE.lock() {
        *guarda = Some((chave, imagem.clone()));
    }
    Ok(imagem)
}

/// Os limites de um logotipo, pelas dimensões do cabeçalho: lado de até 4096 px e 64 MB descomprimidos.
/// `Err` com o motivo (a frase vai depois do nome do arquivo no aviso).
pub fn pode_decodificar(largura: u32, altura: u32) -> Result<(), String> {
    pode_decodificar_com(largura, altura, 4)
}

/// Como [`pode_decodificar`], com os bytes por pixel do decodificado (8 para PNG RGBA de 16 bits).
fn pode_decodificar_com(largura: u32, altura: u32, bytes_por_pixel: u64) -> Result<(), String> {
    if largura == 0 || altura == 0 {
        return Err("está vazio".to_owned());
    }
    let bytes = u64::from(largura) * u64::from(altura) * bytes_por_pixel;
    if largura > LADO_MAXIMO_DA_ENTRADA_PX
        || altura > LADO_MAXIMO_DA_ENTRADA_PX
        || bytes > MEMORIA_MAXIMA_DA_ENTRADA
    {
        return Err(format!(
            "tem {largura} x {altura} px: passa do limite de {LADO_MAXIMO_DA_ENTRADA_PX} px de lado \
             ou de {} MB descomprimidos, e não é desenhado",
            MEMORIA_MAXIMA_DA_ENTRADA / (1024 * 1024)
        ));
    }
    Ok(())
}

/// Decodifica o arquivo (sem cache): lê as dimensões do cabeçalho, recusa o que passa dos limites e só
/// então decodifica, com os mesmos limites no decodificador.
fn decodificar_logotipo(caminho: &Path) -> Result<ImagemDoLogotipo, String> {
    #[cfg(test)]
    DECODIFICACOES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let nome = caminho.display();
    let abrir = || {
        image::ImageReader::open(caminho)
            .and_then(|l| l.with_guessed_format())
            .map_err(|e| format!("o logotipo «{nome}» não pôde ser aberto: {e}"))
    };
    let leitor = abrir()?;
    let formato = leitor.format();
    let decodificador = leitor
        .into_decoder()
        .map_err(|e| format!("o logotipo «{nome}» não é um PNG ou JPEG legível: {e}"))?;
    // S7 (2ª revisão): a conta de memória usa os bytes por pixel do arquivo (8 no PNG RGBA de 16 bits). Um de 16
    // bits grande demais recebe a frase que diz o formato e o que fazer, em vez do "Memory limit exceeded" do
    // decodificador. Um de 16 bits que cabe é lido (o crate reduz a 8 bits).
    let cor = image::ImageDecoder::color_type(&decodificador);
    let bits_por_canal = cor.bits_per_pixel() / u16::from(cor.channel_count().max(1));
    let (largura, altura) = image::ImageDecoder::dimensions(&decodificador);
    let limite = pode_decodificar_com(largura, altura, u64::from(cor.bytes_per_pixel()).max(4));
    if let Err(motivo) = limite {
        if bits_por_canal > 8 {
            let nome_do_formato = match formato {
                Some(image::ImageFormat::Png) => "PNG",
                Some(image::ImageFormat::Jpeg) => "JPEG",
                _ => "imagem",
            };
            return Err(format!(
                "o logotipo «{nome}»: formato de imagem não suportado: {nome_do_formato} de {bits_por_canal} bits; salve em 8 bits ({largura} x {altura} px com 16 bits passa do limite de {LADO_MAXIMO_DA_ENTRADA_PX} px de lado ou de {} MB descomprimidos)",
                MEMORIA_MAXIMA_DA_ENTRADA / (1024 * 1024)
            ));
        }
        return Err(format!("o logotipo «{nome}» {motivo}"));
    }
    let mut leitor = abrir()?;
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

/// O logotipo sai na prancha só se ela foi gravada com o escritório da configuração (R8): o `ESCRITORIO`
/// do carimbo é igual ao nome do escritório da configuração, sem contar espaços repetidos nem nas bordas.
/// Um nome vazio na configuração não põe logotipo.
pub fn logotipo_e_do_escritorio(prancha: &Prancha, escritorio_da_configuracao: &str) -> bool {
    let normal = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let da_configuracao = normal(escritorio_da_configuracao);
    if da_configuracao.is_empty() {
        return false;
    }
    prancha
        .carimbo
        .campos
        .get("ESCRITORIO")
        .is_some_and(|gravado| normal(gravado) == da_configuracao)
}

/// S7 (2ª revisão): se a prancha usa o carimbo de arquitetura, o único que leva o logotipo. O aviso "sem nome
/// do escritório" só vale para elas.
pub fn usa_carimbo_de_arquitetura(prancha: &Prancha) -> bool {
    matches!(
        &prancha.carimbo.modelo,
        ModeloDoCarimbo::Bloco { nome } if nome == NOME_DO_BLOCO_ARQUITETURA
    )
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
/// de arquitetura gravada com o escritório da configuração (R8), nenhuma para as outras. Para o PDF
/// (ver `gerar_pdf_com_imagens`).
pub fn imagens_do_logotipo(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
    logotipo: &ImagemDoLogotipo,
    escritorio_da_configuracao: &str,
) -> Vec<Vec<ImagemDaPagina>> {
    pranchas
        .iter()
        .map(|id| {
            projeto
                .obter(*id)
                .filter(|p| logotipo_e_do_escritorio(p, escritorio_da_configuracao))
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

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::atomic::Ordering;

    fn png(nome: &str, largura: u32, altura: u32) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("axiordos-cache-logotipo-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join(format!("{nome}.png"));
        image::RgbaImage::from_pixel(largura, altura, image::Rgba([10, 20, 30, 255]))
            .save(&caminho)
            .unwrap();
        caminho
    }

    #[test]
    fn limites_pelas_dimensoes_do_cabecalho() {
        assert!(pode_decodificar(4096, 4096).is_ok(), "64 MB exatos entram");
        assert!(pode_decodificar(4097, 1).is_err());
        assert!(pode_decodificar(1, 4097).is_err());
        assert!(pode_decodificar(0, 10).is_err());
        assert!(pode_decodificar(1000, 100).is_ok());
    }

    /// R9: o logotipo já lido vem do cache enquanto o arquivo tem o mesmo caminho, data e tamanho; quando o
    /// arquivo muda, ele é lido de novo. Um só teste, porque o contador de leituras é global.
    #[test]
    fn logotipo_fica_em_cache_ate_o_arquivo_mudar() {
        let caminho = png("cache", 20, 10);
        // Mesma data de modificação nos dois arquivos: a chave muda só pelo tamanho em bytes.
        let data = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
        fixar_data(&caminho, data);
        let tamanho_antigo = std::fs::metadata(&caminho).unwrap().len();
        let antes = DECODIFICACOES.load(Ordering::SeqCst);
        let primeiro = carregar_logotipo(&caminho).expect("carrega");
        let segundo = carregar_logotipo(&caminho).expect("carrega de novo");
        assert_eq!(primeiro, segundo);
        assert_eq!(
            DECODIFICACOES.load(Ordering::SeqCst) - antes,
            1,
            "a segunda leitura vem do cache"
        );
        // Outro arquivo no mesmo caminho, com a mesma data e outro tamanho: a chave muda e o logotipo é lido
        // de novo. Pixels variados, por posição: um liso comprime tanto que pode ter o mesmo tamanho do antigo.
        image::RgbaImage::from_fn(40, 10, |x, y| {
            image::Rgba([
                ((x * 37) + (y * 11)) as u8,
                ((x * 5) ^ (y * 29)) as u8,
                ((x * x) + (y * 7)) as u8,
                255,
            ])
        })
        .save(&caminho)
        .unwrap();
        fixar_data(&caminho, data);
        let tamanho_novo = std::fs::metadata(&caminho).unwrap().len();
        assert_ne!(
            tamanho_antigo, tamanho_novo,
            "os dois arquivos precisam ter tamanhos em bytes diferentes"
        );
        let depois = carregar_logotipo(&caminho).expect("carrega o novo");
        assert_eq!((depois.largura_px, depois.altura_px), (40, 10));
        assert_eq!(DECODIFICACOES.load(Ordering::SeqCst) - antes, 2);
    }

    fn fixar_data(caminho: &Path, data: SystemTime) {
        std::fs::OpenOptions::new()
            .write(true)
            .open(caminho)
            .unwrap()
            .set_modified(data)
            .unwrap();
    }
}
