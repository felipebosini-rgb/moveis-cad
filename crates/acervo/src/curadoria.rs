//! Curadoria do acervo: transforma os originais de cada item no layout de `acervo/` e gera o ZIP da release.
//!
//! Só roda na máquina de quem cura o acervo (feature `curadoria`). Sem rede: os originais já estão
//! numa pasta de entrada, e a ferramenta é `cargo run -p acervo --release --features curadoria
//! --bin curadoria-acervo -- <lista.json> <entrada> <saida>`.
//!
//! # Lista (`lista.json`)
//!
//! Os metadados de cada item, sem os arquivos (eles vêm da pasta de entrada):
//!
//! ```json
//! { "versao": "acervo-v1", "itens": [ { "id": "ambientcg/Wood049", "revisao": 1, "nome": "...",
//!   "categoria": "madeira", "fonte": "ambientCG", "url": "https://...", "autor": "...",
//!   "licenca": "CC0-1.0", "obtido_em": "2026-12-05", "tamanho_mm": [600, 600],
//!   "alterado_extra": "opcional, somado à descrição automática" } ] }
//! ```
//!
//! `aviso` (obrigatório em Apache-2.0), `tamanho_mm` (obrigatório em material com imagem) e `valores`
//! são opcionais, como no manifesto. Campos desconhecidos são recusados.
//!
//! # Entrada (`entrada/<id com "/" trocado por "__">/`)
//!
//! Os originais, nomeados pelo papel: `cor.(jpg|jpeg|png)`, `relevo.(jpg|jpeg|png)`,
//! `rugosidade.(jpg|jpeg|png)`, `ceu.hdr`, `objeto.glb`, `valores.json`. Qualquer outro nome é erro.
//! Relevo é **normal map na convenção OpenGL (eixo Y para cima)**: a ferramenta não converte.
//!
//! # Saída (`saida/`)
//!
//! - Material: `materiais/<fonte>-<codigo em minúsculas>/` com `cor.jpg` (JPEG 90), `relevo.jpg`
//!   (JPEG 95), `rugosidade.jpg` (tons de cinza, JPEG 90) e `miniatura.jpg` (256 px, JPEG 85).
//!   Imagens com lado maior que 2048 px são reduzidas (Lanczos3); nunca são ampliadas.
//! - Céu: `ceus/<codigo em minúsculas>.hdr`, copiado sem mudar (confere só o cabeçalho Radiance).
//!   Em céu, objeto e valores, `alterado` diz "sem alteração" só quando não há `alterado_extra`: o texto
//!   extra descreve o que a curadoria anterior (fora desta ferramenta) mudou no original.
//! - Objeto: `objetos/<codigo em minúsculas>.glb`, copiado sem mudar (até 3 MiB, cabeçalho `glTF`).
//! - Valores: `valores/<codigo>.json`, copiado sem mudar (JSON válido).
//! - `acervo.json`: o manifesto, já validado antes de ser gravado. Os textos de `LICENCAS/` não são
//!   gerados aqui: ficam no Git.
//! - `<versao>.zip`: todos os arquivos do manifesto, menos `acervo.json` e `LICENCAS`, em ordem
//!   alfabética de caminho, com data fixa (1980-01-01) e permissões fixas. Mesma entrada, mesmos bytes.
//!   Imagens e GLB vão sem compressão (`Stored`); JSON, comprimido (`Deflated`).
//!
//! A conferência roda antes de gravar: se a lista ou a entrada forem recusadas, nada é gravado. Um erro de
//! disco durante a gravação pode deixar arquivos parciais: rode de novo depois de corrigir.
//!
//! Limites de leitura: `lista.json` e `valores.json` até 4 MiB; imagem, céu e objeto até os limites de
//! `acervo::ARQUIVO_MAXIMO_BYTES` e de 3 MiB (GLB). Só arquivo comum é lido: pasta, FIFO e dispositivo não.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use image::{
    DynamicImage, ExtendedColorType, GenericImageView, ImageFormat, ImageReader,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::erro::ErroAcervo;
use crate::manifesto::{
    ARQUIVO_MAXIMO_BYTES, ArquivoDoItem, Categoria, FORMATO, Item, MANIFESTO_MAXIMO_BYTES,
    Manifesto, Papel, Valores, hexadecimal, sha256_hex, validar_caminho_arquivo, validar_id,
    validar_manifesto,
};
use crate::pasta::caminho_no_disco;

const LADO_MAXIMO_COR: u32 = 2048;
const LADO_MINIATURA: u32 = 256;
const QUALIDADE_COR: u8 = 90;
const QUALIDADE_RELEVO: u8 = 95;
const QUALIDADE_RUGOSIDADE: u8 = 90;
const QUALIDADE_MINIATURA: u8 = 85;
const OBJETO_MAXIMO_BYTES: u64 = 3 * 1024 * 1024;
/// `valores.json` tem o mesmo limite do `acervo.json`.
const VALORES_MAXIMO_BYTES: u64 = MANIFESTO_MAXIMO_BYTES as u64;

/// Lista de metadados lida de `lista.json`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lista {
    pub versao: String,
    pub itens: Vec<ItemDaLista>,
}

/// Metadados de um item, como na lista (sem os arquivos).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDaLista {
    pub id: String,
    pub revisao: u32,
    pub nome: String,
    pub categoria: Categoria,
    pub fonte: String,
    pub url: String,
    pub autor: String,
    pub licenca: String,
    #[serde(default)]
    pub aviso: Option<String>,
    pub obtido_em: String,
    #[serde(default)]
    pub tamanho_mm: Option<[f64; 2]>,
    #[serde(default)]
    pub valores: Option<Valores>,
    #[serde(default)]
    pub alterado_extra: Option<String>,
}

/// O que a curadoria produziu: o manifesto gravado e o ZIP da release.
#[derive(Debug, Clone, PartialEq)]
pub struct Resumo {
    pub manifesto: Manifesto,
    pub zip: PathBuf,
    pub zip_sha256: String,
    pub zip_bytes: u64,
}

/// Cura o acervo: lê a lista e a entrada, grava a saída (`acervo.json` e o ZIP) e devolve o resumo.
///
/// Tudo é conferido antes de gravar: cada item monta seus arquivos em memória, o manifesto inteiro passa
/// por [`validar_manifesto`], e só então os arquivos vão para o disco. Se algo for recusado, nada é gravado.
pub fn curar(lista_caminho: &Path, entrada: &Path, saida: &Path) -> Result<Resumo, ErroAcervo> {
    let bytes = ler_original(lista_caminho, MANIFESTO_MAXIMO_BYTES as u64, "lista.json")?;
    let lista: Lista = serde_json::from_slice(&bytes)
        .map_err(|erro| curadoria(format!("lista.json inválida: {erro}")))?;

    let mut plano = Plano::default();
    let mut itens = Vec::with_capacity(lista.itens.len());
    for item in lista.itens {
        validar_id(&item.id)
            .map_err(|motivo| curadoria(format!("id \"{}\": {motivo}", item.id)))?;
        let pasta_entrada = entrada.join(item.id.replace('/', "__"));
        let originais = encontrar_originais(&pasta_entrada, &item.id)?;
        itens.push(processar_item(item, originais, &mut plano)?);
    }

    let manifesto = Manifesto {
        formato: FORMATO,
        versao: lista.versao,
        itens,
    };
    validar_manifesto(&manifesto)?;
    let texto = serde_json::to_string_pretty(&manifesto)
        .map_err(|erro| curadoria(format!("não foi possível gerar o acervo.json: {erro}")))?;

    fs::create_dir_all(saida).map_err(|erro| ErroAcervo::io(saida, erro))?;
    for arquivo in &plano.arquivos {
        gravar_arquivo(saida, arquivo)?;
    }
    let caminho_manifesto = saida.join("acervo.json");
    fs::write(&caminho_manifesto, format!("{texto}\n"))
        .map_err(|erro| ErroAcervo::io(&caminho_manifesto, erro))?;

    let (zip, zip_sha256, zip_bytes) = gravar_zip(saida, &manifesto, &plano.arquivos)?;
    Ok(Resumo {
        manifesto,
        zip,
        zip_sha256,
        zip_bytes,
    })
}

/// Um arquivo da saída com os bytes já prontos em memória (ainda não gravado).
struct Planejado {
    caminho: String,
    bytes: Vec<u8>,
}

/// Tudo o que a curadoria vai gravar, montado antes de tocar no disco.
#[derive(Default)]
struct Plano {
    arquivos: Vec<Planejado>,
    /// Caminhos já usados, em minúsculas: repetição é recusada sem diferenciar caixa.
    caminhos: HashSet<String>,
}

impl Plano {
    /// Registra um arquivo da saída. O caminho passa pelas mesmas regras do manifesto, e repetição
    /// (sem diferenciar caixa) é recusada logo, sem esperar a validação final.
    fn planejar(
        &mut self,
        relativo: &str,
        papel: Papel,
        bytes: Vec<u8>,
    ) -> Result<ArquivoDoItem, ErroAcervo> {
        validar_caminho_arquivo(relativo)
            .map_err(|motivo| curadoria(format!("caminho {relativo}: {motivo}")))?;
        if !self.caminhos.insert(relativo.to_ascii_lowercase()) {
            return Err(curadoria(format!(
                "caminho repetido (sem diferenciar maiúsculas): {relativo}"
            )));
        }
        let registro = ArquivoDoItem {
            caminho: relativo.to_string(),
            papel,
            sha256: sha256_hex(&bytes),
            bytes: bytes.len() as u64,
        };
        self.arquivos.push(Planejado {
            caminho: relativo.to_string(),
            bytes,
        });
        Ok(registro)
    }
}

/// Um original da entrada: o papel que ele tem e o caminho do arquivo.
type Original = (Papel, PathBuf);

fn processar_item(
    item: ItemDaLista,
    originais: Vec<Original>,
    plano: &mut Plano,
) -> Result<Item, ErroAcervo> {
    let (fonte, codigo) = item
        .id
        .split_once('/')
        .ok_or_else(|| curadoria(format!("id \"{}\" sem barra", item.id)))?;
    let pasta_material = format!("materiais/{fonte}-{}", codigo.to_lowercase());
    let mut arquivos = Vec::new();
    let mut descricoes = Vec::new();

    for (papel, origem) in originais {
        let nome = origem
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let material = item.categoria.e_material();
        match papel {
            Papel::Cor if material => {
                let (bytes, descricao, cor) =
                    converter_imagem(&origem, "cor", false, QUALIDADE_COR)?;
                arquivos.push(plano.planejar(
                    &format!("{pasta_material}/cor.jpg"),
                    Papel::Cor,
                    bytes,
                )?);
                descricoes.push(descricao);

                let miniatura = encolher(&cor, LADO_MINIATURA).unwrap_or(cor);
                let rgb = miniatura.to_rgb8();
                let (largura, altura) = rgb.dimensions();
                let bytes = gravar_jpeg(
                    rgb.as_raw(),
                    largura,
                    altura,
                    ExtendedColorType::Rgb8,
                    QUALIDADE_MINIATURA,
                )?;
                arquivos.push(plano.planejar(
                    &format!("{pasta_material}/miniatura.jpg"),
                    Papel::Miniatura,
                    bytes,
                )?);
                descricoes.push(format!(
                    "miniatura: {largura} px no lado maior, JPEG {QUALIDADE_MINIATURA}"
                ));
            }
            Papel::Relevo if material => {
                let (bytes, descricao, _) =
                    converter_imagem(&origem, "relevo", false, QUALIDADE_RELEVO)?;
                arquivos.push(plano.planejar(
                    &format!("{pasta_material}/relevo.jpg"),
                    Papel::Relevo,
                    bytes,
                )?);
                descricoes.push(descricao);
            }
            Papel::Rugosidade if material => {
                let (bytes, descricao, _) =
                    converter_imagem(&origem, "rugosidade", true, QUALIDADE_RUGOSIDADE)?;
                arquivos.push(plano.planejar(
                    &format!("{pasta_material}/rugosidade.jpg"),
                    Papel::Rugosidade,
                    bytes,
                )?);
                descricoes.push(descricao);
            }
            Papel::Ceu if item.categoria == Categoria::Ceu => {
                let bytes = ler_original(&origem, ARQUIVO_MAXIMO_BYTES, &nome)?;
                if !(bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE")) {
                    return Err(curadoria(format!(
                        "{nome}: não é um HDR Radiance (cabeçalho #?RADIANCE ou #?RGBE)"
                    )));
                }
                let caminho = format!("ceus/{}.hdr", codigo.to_lowercase());
                arquivos.push(plano.planejar(&caminho, Papel::Ceu, bytes)?);
                if item.alterado_extra.is_none() {
                    descricoes.push("sem alteração".into());
                }
            }
            Papel::Objeto if item.categoria == Categoria::Objeto => {
                let bytes = ler_original(&origem, OBJETO_MAXIMO_BYTES, &nome)?;
                if !bytes.starts_with(b"glTF") {
                    return Err(curadoria(format!("{nome}: não é um GLB (cabeçalho glTF)")));
                }
                arquivos.push(plano.planejar(
                    &format!("objetos/{}.glb", codigo.to_lowercase()),
                    Papel::Objeto,
                    bytes,
                )?);
                if item.alterado_extra.is_none() {
                    descricoes.push("sem alteração".into());
                }
            }
            Papel::Valores if item.categoria == Categoria::Valores => {
                let bytes = ler_original(&origem, VALORES_MAXIMO_BYTES, &nome)?;
                serde_json::from_slice::<serde::de::IgnoredAny>(&bytes)
                    .map_err(|erro| curadoria(format!("{nome}: JSON inválido ({erro})")))?;
                arquivos.push(plano.planejar(
                    &format!("valores/{codigo}.json"),
                    Papel::Valores,
                    bytes,
                )?);
                if item.alterado_extra.is_none() {
                    descricoes.push("sem alteração".into());
                }
            }
            _ => {
                return Err(curadoria(format!(
                    "{}: o arquivo {nome} não cabe na categoria {}",
                    item.id,
                    item.categoria.nome()
                )));
            }
        }
    }

    if let Some(extra) = &item.alterado_extra {
        descricoes.push(extra.clone());
    }
    let alterado = if descricoes.is_empty() {
        "sem alteração".to_string()
    } else {
        descricoes.join("; ")
    };
    Ok(Item {
        id: item.id,
        revisao: item.revisao,
        nome: item.nome,
        categoria: item.categoria,
        fonte: item.fonte,
        url: item.url,
        autor: item.autor,
        licenca: item.licenca,
        aviso: item.aviso,
        obtido_em: item.obtido_em,
        arquivos,
        tamanho_mm: item.tamanho_mm,
        valores: item.valores,
        alterado,
    })
}

/// Lista os originais da pasta do item, por papel. Recusa nome desconhecido, link, pasta e papel repetido.
fn encontrar_originais(pasta: &Path, id: &str) -> Result<Vec<Original>, ErroAcervo> {
    let meta = fs::symlink_metadata(pasta).map_err(|erro| {
        if erro.kind() == io::ErrorKind::NotFound {
            curadoria(format!(
                "item \"{id}\": falta a pasta de entrada {}",
                pasta.display()
            ))
        } else {
            ErroAcervo::io(pasta, erro)
        }
    })?;
    if !meta.is_dir() {
        return Err(curadoria(format!(
            "item \"{id}\": {} não é pasta",
            pasta.display()
        )));
    }

    let mut achados: Vec<Original> = Vec::new();
    for entrada in fs::read_dir(pasta).map_err(|erro| ErroAcervo::io(pasta, erro))? {
        let caminho = entrada.map_err(|erro| ErroAcervo::io(pasta, erro))?.path();
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let meta = fs::symlink_metadata(&caminho).map_err(|erro| ErroAcervo::io(&caminho, erro))?;
        if !meta.is_file() {
            return Err(curadoria(format!(
                "item \"{id}\": {nome} não é um arquivo comum"
            )));
        }
        let papel = papel_do_nome(&nome).ok_or_else(|| {
            curadoria(format!(
                "item \"{id}\": arquivo de nome desconhecido {nome} (use cor, relevo, rugosidade, ceu, objeto ou valores)"
            ))
        })?;
        if achados.iter().any(|(p, _)| *p == papel) {
            return Err(curadoria(format!(
                "item \"{id}\": há mais de um arquivo do papel {}",
                papel.nome()
            )));
        }
        achados.push((papel, caminho));
    }
    achados.sort_by_key(|(papel, _)| *papel);
    Ok(achados)
}

/// Papel de um nome de arquivo da entrada, ou `None` se o nome não é um dos aceitos.
fn papel_do_nome(nome: &str) -> Option<Papel> {
    let (base, extensao) = nome.rsplit_once('.')?;
    match (base, extensao) {
        ("cor", "jpg" | "jpeg" | "png") => Some(Papel::Cor),
        ("relevo", "jpg" | "jpeg" | "png") => Some(Papel::Relevo),
        ("rugosidade", "jpg" | "jpeg" | "png") => Some(Papel::Rugosidade),
        ("ceu", "hdr") => Some(Papel::Ceu),
        ("objeto", "glb") => Some(Papel::Objeto),
        ("valores", "json") => Some(Papel::Valores),
        _ => None,
    }
}

/// Converte uma imagem de material: reduz se preciso, recodifica em JPEG (ou tons de cinza).
/// Devolve os bytes, a descrição automática e a imagem já reduzida (para a miniatura).
fn converter_imagem(
    origem: &Path,
    nome: &str,
    cinza: bool,
    qualidade: u8,
) -> Result<(Vec<u8>, String, DynamicImage), ErroAcervo> {
    let original = ler_imagem(origem)?;
    let dimensoes = original.dimensions();
    let (imagem, reducao) = match encolher(&original, LADO_MAXIMO_COR) {
        Some(reduzida) => {
            let (l, a) = reduzida.dimensions();
            let texto = format!(
                "reduzido de {}x{} para {l}x{a} px, ",
                dimensoes.0, dimensoes.1
            );
            (reduzida, texto)
        }
        None => (original, String::new()),
    };
    let (bytes, forma) = if cinza {
        let luma = imagem.to_luma8();
        let (l, a) = luma.dimensions();
        let bytes = gravar_jpeg(luma.as_raw(), l, a, ExtendedColorType::L8, qualidade)?;
        (bytes, "tons de cinza e JPEG")
    } else {
        let rgb = imagem.to_rgb8();
        let (l, a) = rgb.dimensions();
        let bytes = gravar_jpeg(rgb.as_raw(), l, a, ExtendedColorType::Rgb8, qualidade)?;
        (bytes, "JPEG")
    };
    let descricao = format!("{nome}: {reducao}{forma} {qualidade}");
    Ok((bytes, descricao, imagem))
}

/// Lê uma imagem PNG ou JPEG (pelo conteúdo, não pelo nome), com o limite de `ARQUIVO_MAXIMO_BYTES`.
/// Outro formato é erro.
fn ler_imagem(origem: &Path) -> Result<DynamicImage, ErroAcervo> {
    let nome = origem
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = ler_original(origem, ARQUIVO_MAXIMO_BYTES, &nome)?;
    let leitor = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|erro| ErroAcervo::io(origem, erro))?;
    if !matches!(leitor.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
        return Err(curadoria(format!(
            "{}: a imagem precisa ser JPEG ou PNG",
            origem.display()
        )));
    }
    leitor.decode().map_err(|erro| {
        curadoria(format!(
            "{}: não foi possível decodificar ({erro})",
            origem.display()
        ))
    })
}

/// Reduz para caber em `lado` x `lado` (proporção mantida), só se o lado maior passar de `lado`.
fn encolher(imagem: &DynamicImage, lado: u32) -> Option<DynamicImage> {
    let (largura, altura) = (imagem.width(), imagem.height());
    (largura.max(altura) > lado).then(|| imagem.resize(lado, lado, FilterType::Lanczos3))
}

fn gravar_jpeg(
    pixels: &[u8],
    largura: u32,
    altura: u32,
    cor: ExtendedColorType,
    qualidade: u8,
) -> Result<Vec<u8>, ErroAcervo> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, qualidade)
        .encode(pixels, largura, altura, cor)
        .map_err(|erro| curadoria(format!("não foi possível codificar JPEG ({erro})")))?;
    Ok(bytes)
}

/// Lê um original inteiro, com limite de `maximo` bytes. Só arquivo comum: pasta, FIFO e dispositivo são
/// recusados antes de abrir (um `/dev/zero` daria tamanho 0), e a leitura para em `maximo`+1.
fn ler_original(caminho: &Path, maximo: u64, nome: &str) -> Result<Vec<u8>, ErroAcervo> {
    let meta = fs::metadata(caminho).map_err(|erro| ErroAcervo::io(caminho, erro))?;
    if !meta.is_file() {
        return Err(curadoria(format!("{nome} não é um arquivo comum")));
    }
    let arquivo = File::open(caminho).map_err(|erro| ErroAcervo::io(caminho, erro))?;
    let mut bytes = Vec::new();
    arquivo
        .take(maximo.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|erro| ErroAcervo::io(caminho, erro))?;
    if bytes.len() as u64 > maximo {
        return Err(curadoria(format!(
            "{nome} passa do limite de {maximo} bytes"
        )));
    }
    Ok(bytes)
}

/// Grava um arquivo planejado na saída (cria as pastas que faltam).
fn gravar_arquivo(saida: &Path, arquivo: &Planejado) -> Result<(), ErroAcervo> {
    let caminho = saida.join(caminho_no_disco(&arquivo.caminho));
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).map_err(|erro| ErroAcervo::io(pai, erro))?;
    }
    fs::write(&caminho, &arquivo.bytes).map_err(|erro| ErroAcervo::io(&caminho, erro))
}

/// Grava o ZIP da release: arquivos do manifesto menos `acervo.json` e `LICENCAS`, em ordem alfabética,
/// com data e permissões fixas, para que a mesma entrada dê os mesmos bytes.
fn gravar_zip(
    saida: &Path,
    manifesto: &Manifesto,
    arquivos: &[Planejado],
) -> Result<(PathBuf, String, u64), ErroAcervo> {
    // Os bytes vêm da memória: o que foi conferido é exatamente o que entra no ZIP.
    let mut ordem: Vec<&Planejado> = arquivos.iter().collect();
    ordem.sort_by(|a, b| a.caminho.cmp(&b.caminho));

    let caminho_zip = saida.join(format!("{}.zip", manifesto.versao));
    let destino = File::create(&caminho_zip).map_err(|erro| ErroAcervo::io(&caminho_zip, erro))?;
    let data = zip::DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).map_err(erro_zip)?;
    let mut zip = zip::ZipWriter::new(destino);
    for arquivo in ordem {
        let metodo = if arquivo.caminho.ends_with(".json") {
            zip::CompressionMethod::Deflated
        } else {
            zip::CompressionMethod::Stored
        };
        let opcoes = zip::write::SimpleFileOptions::default()
            .compression_method(metodo)
            .last_modified_time(data)
            .unix_permissions(0o644);
        zip.start_file(arquivo.caminho.as_str(), opcoes)
            .map_err(erro_zip)?;
        zip.write_all(&arquivo.bytes)
            .map_err(|erro| ErroAcervo::io(&caminho_zip, erro))?;
    }
    zip.finish().map_err(erro_zip)?;

    let tamanho = fs::metadata(&caminho_zip)
        .map_err(|erro| ErroAcervo::io(&caminho_zip, erro))?
        .len();
    let sha = sha256_de_arquivo(&caminho_zip)?;
    Ok((caminho_zip, sha, tamanho))
}

fn sha256_de_arquivo(caminho: &Path) -> Result<String, ErroAcervo> {
    let mut arquivo = File::open(caminho).map_err(|erro| ErroAcervo::io(caminho, erro))?;
    let mut hasher = Sha256::new();
    let mut bloco = vec![0u8; 1024 * 1024];
    loop {
        let lidos = arquivo
            .read(&mut bloco)
            .map_err(|erro| ErroAcervo::io(caminho, erro))?;
        if lidos == 0 {
            break;
        }
        hasher.update(&bloco[..lidos]);
    }
    Ok(hexadecimal(hasher.finalize().as_slice()))
}

fn erro_zip(erro: impl std::fmt::Display) -> ErroAcervo {
    ErroAcervo::Curadoria(format!("não foi possível montar o ZIP ({erro})"))
}

fn curadoria(texto: String) -> ErroAcervo {
    ErroAcervo::Curadoria(texto)
}
