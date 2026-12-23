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
//! Objeto (`"categoria": "objeto"`) leva `subcategoria` (`sofa`, `cadeira`, `mesa`, `cama`, `armario`,
//! `luminaria`, `planta`, `eletro`, `louca`, `tapete`, `decoracao`) e `apoio` (`chao`, `parede`, `teto`,
//! `bancada`), **obrigatórios**. `medida_mm` (`[L, P, A]` em mm) é opcional: se vier, é a medida esperada
//! e a curadoria recusa quando algum lado difere do modelo mais que o maior entre 5 mm e 2% do valor da
//! lista. A medida gravada é **sempre** a calculada do GLB, arredondada para 0,1 mm (ver
//! [`medida_do_glb`]). Nas outras categorias, esses três campos são recusados.
//!
//! # Entrada (`entrada/<id com "/" trocado por "__">/`)
//!
//! Os originais, nomeados pelo papel: `cor.(jpg|jpeg|png)`, `relevo.(jpg|jpeg|png)`,
//! `rugosidade.(jpg|jpeg|png)`, `ceu.hdr`, `objeto.glb`, `miniatura.(jpg|jpeg|png)` e `valores.json`. Qualquer
//! outro nome é erro. Objeto leva a miniatura como original (a ferramenta `preparar-objeto` gera `miniatura.jpg`);
//! no pacote de objetos ela é obrigatória, e o `acervo.json` recusa objeto sem ela.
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
//! - Objeto: `objetos/<codigo em minúsculas>.glb`, copiado sem mudar (até 3 MiB, cabeçalho `glTF`). A
//!   medida sai do próprio GLB com o leitor do importador, na caixa que o programa insere (eixo para cima,
//!   unidade do arquivo e nós); a recusa vale para GLB ilegível, sem triângulo, ou com medida fora de
//!   [1, 20000] mm. `curadoria-acervo medir <pasta>` imprime a medida de cada objeto instalado.
//! - Miniatura de objeto: `objetos/<codigo em minúsculas>-miniatura.(jpg|png)`, copiada sem mudar (tem de ser
//!   JPEG ou PNG que se decodifica).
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
    ARQUIVO_MAXIMO_BYTES, Apoio, ArquivoDoItem, Categoria, FORMATO, Item, MANIFESTO_MAXIMO_BYTES,
    MEDIDA_OBJETO_MM_MAXIMO, MEDIDA_OBJETO_MM_MINIMO, Manifesto, Papel, Subcategoria, Valores,
    hexadecimal, sha256_hex, validar_caminho_arquivo, validar_id, validar_manifesto,
};
use crate::pasta::caminho_no_disco;
use importador::cena::Eixo;
use importador::recursos::SemRecursos;
use importador::{Cena, Formato, Opcoes};

const LADO_MAXIMO_COR: u32 = 2048;
const LADO_MINIATURA: u32 = 256;
const QUALIDADE_COR: u8 = 90;
const QUALIDADE_RELEVO: u8 = 95;
const QUALIDADE_RUGOSIDADE: u8 = 90;
const QUALIDADE_MINIATURA: u8 = 85;
const OBJETO_MAXIMO_BYTES: u64 = 3 * 1024 * 1024;
/// Miniatura de objeto (`miniatura.jpg` ou `.png`, a imagem de 256 px que a ferramenta de curadoria de objetos
/// gera): até 4 MiB, folga sobre os 256 px.
const MINIATURA_OBJETO_MAXIMO_BYTES: u64 = 4 * 1024 * 1024;
/// Tolerância da medida da lista contra a calculada: o maior entre 5 mm e 2% do valor da lista.
const TOLERANCIA_MM_MINIMA: f64 = 5.0;
const TOLERANCIA_FRACAO: f64 = 0.02;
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
    /// Título da obra original: obrigatório em CC-BY-4.0 (a validação do manifesto recusa sem ele).
    #[serde(default)]
    pub titulo_original: Option<String>,
    #[serde(default)]
    pub aviso: Option<String>,
    /// Aviso do licenciador em texto (até 600 caracteres), que o crédito do objeto leva.
    #[serde(default)]
    pub aviso_do_licenciador: Option<String>,
    pub obtido_em: String,
    #[serde(default)]
    pub tamanho_mm: Option<[f64; 2]>,
    #[serde(default)]
    pub valores: Option<Valores>,
    #[serde(default)]
    pub alterado_extra: Option<String>,
    /// Obrigatório em objeto; recusado nas outras categorias.
    #[serde(default)]
    pub subcategoria: Option<Subcategoria>,
    /// Obrigatório em objeto; recusado nas outras categorias.
    #[serde(default)]
    pub apoio: Option<Apoio>,
    /// Medida esperada (L, P, A em mm). Só objeto. Se vier, a curadoria recusa quando o modelo difere
    /// mais que a tolerância (ver [`TOLERANCIA_MM_MINIMA`] e [`TOLERANCIA_FRACAO`]).
    #[serde(default)]
    pub medida_mm: Option<[f64; 3]>,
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
    let mut medida_calculada: Option<[f64; 3]> = None;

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
                let medida = medida_do_glb(&bytes)
                    .map_err(|motivo| curadoria(format!("{}: {motivo}", item.id)))?;
                medida_calculada = Some(medida);
                arquivos.push(plano.planejar(
                    &format!("objetos/{}.glb", codigo.to_lowercase()),
                    Papel::Objeto,
                    bytes,
                )?);
                if item.alterado_extra.is_none() {
                    descricoes.push("sem alteração".into());
                }
            }
            Papel::Miniatura if item.categoria == Categoria::Objeto => {
                let bytes = ler_original(&origem, MINIATURA_OBJETO_MAXIMO_BYTES, &nome)?;
                let extensao = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                    "jpg"
                } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                    "png"
                } else {
                    return Err(curadoria(format!("{nome}: não é JPEG nem PNG")));
                };
                image::load_from_memory(&bytes)
                    .map_err(|erro| curadoria(format!("{nome}: imagem ilegível ({erro})")))?;
                arquivos.push(plano.planejar(
                    &format!("objetos/{}-miniatura.{extensao}", codigo.to_lowercase()),
                    Papel::Miniatura,
                    bytes,
                )?);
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
    let campos = campos_de_objeto(&item, medida_calculada)?;
    Ok(Item {
        id: item.id,
        revisao: item.revisao,
        nome: item.nome,
        categoria: item.categoria,
        fonte: item.fonte,
        url: item.url,
        autor: item.autor,
        licenca: item.licenca,
        titulo_original: item.titulo_original,
        aviso: item.aviso,
        aviso_do_licenciador: item.aviso_do_licenciador,
        obtido_em: item.obtido_em,
        arquivos,
        tamanho_mm: item.tamanho_mm,
        valores: item.valores,
        alterado,
        subcategoria: campos.subcategoria,
        medida_mm: campos.medida_mm,
        apoio: campos.apoio,
    })
}

/// Os campos que só objeto tem, já conferidos.
struct CamposDeObjeto {
    subcategoria: Option<Subcategoria>,
    apoio: Option<Apoio>,
    medida_mm: Option<[f64; 3]>,
}

/// Subcategoria, apoio e medida do item. Em objeto, subcategoria e apoio são obrigatórios na lista e a
/// medida vem do GLB (arredondada para 0,1 mm); se a lista trouxe `medida_mm`, ela é conferida antes.
/// Nas outras categorias, os três campos são recusados.
fn campos_de_objeto(
    item: &ItemDaLista,
    calculada: Option<[f64; 3]>,
) -> Result<CamposDeObjeto, ErroAcervo> {
    if item.categoria != Categoria::Objeto {
        if item.subcategoria.is_some() || item.apoio.is_some() || item.medida_mm.is_some() {
            return Err(curadoria(format!(
                "{}: subcategoria, apoio e medida_mm só valem para objeto",
                item.id
            )));
        }
        return Ok(CamposDeObjeto {
            subcategoria: None,
            apoio: None,
            medida_mm: None,
        });
    }
    let subcategoria = item.subcategoria.ok_or_else(|| {
        curadoria(format!(
            "{}: objeto precisa de subcategoria na lista",
            item.id
        ))
    })?;
    let apoio = item
        .apoio
        .ok_or_else(|| curadoria(format!("{}: objeto precisa de apoio na lista", item.id)))?;
    let calculada =
        calculada.ok_or_else(|| curadoria(format!("{}: falta o arquivo objeto.glb", item.id)))?;
    if let Some(esperada) = item.medida_mm {
        conferir_medida_da_lista(&item.id, esperada, calculada)?;
    }
    Ok(CamposDeObjeto {
        subcategoria: Some(subcategoria),
        apoio: Some(apoio),
        medida_mm: Some(arredondar_decimo(calculada)),
    })
}

/// Recusa a medida da lista que não bate com a do modelo: num lado, a diferença passa da maior entre
/// 5 mm e 2% do valor da lista. Valor da lista absurdo (fora de [1, 20000] mm) também é recusado.
fn conferir_medida_da_lista(
    id: &str,
    esperada: [f64; 3],
    calculada: [f64; 3],
) -> Result<(), ErroAcervo> {
    for (lado, (e, c)) in esperada.iter().zip(calculada.iter()).enumerate() {
        let nome = ["largura", "profundidade", "altura"][lado];
        if !e.is_finite() || !(MEDIDA_OBJETO_MM_MINIMO..=MEDIDA_OBJETO_MM_MAXIMO).contains(e) {
            return Err(curadoria(format!(
                "{id}: medida_mm da lista ({nome}) fora da faixa [1, 20000] mm"
            )));
        }
        let tolerancia = (e * TOLERANCIA_FRACAO).max(TOLERANCIA_MM_MINIMA);
        if (c - e).abs() > tolerancia {
            return Err(curadoria(format!(
                "{id}: a lista diz {e:.1} mm de {nome} e o modelo tem {c:.1} mm (passa da tolerância de {tolerancia:.1} mm)"
            )));
        }
    }
    Ok(())
}

fn arredondar_decimo(valor: [f64; 3]) -> [f64; 3] {
    valor.map(|lado| (lado * 10.0).round() / 10.0)
}

/// Medida do modelo GLB em mm, como o programa o insere: largura (X), profundidade (Y) e altura (Z), com Z
/// para cima. A caixa é a mesma de `vista3d::caixa_da_decoracao` (eixo para cima, unidade do arquivo e a
/// matriz global de cada nó com malha); a prova disso é um teste no `editor`. Erro em português, sem pânico:
/// GLB ilegível, sem triângulo, ou com lado não finito ou fora de [1, 20000] mm.
pub fn medida_do_glb(bytes: &[u8]) -> Result<[f64; 3], String> {
    let cena = importador::ler_bytes(Formato::Glb, bytes, &SemRecursos, &Opcoes::default())
        .map_err(|erro| format!("GLB não lido ({erro})"))?;
    let (min, max) = caixa_do_modelo(&cena).ok_or("o modelo não tem triângulos")?;
    let medida = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    for lado in medida {
        if !lado.is_finite() || !(MEDIDA_OBJETO_MM_MINIMO..=MEDIDA_OBJETO_MM_MAXIMO).contains(&lado)
        {
            return Err(format!(
                "medida {lado:.1} mm fora da faixa [1, 20000] mm (escala do modelo?)"
            ));
        }
    }
    Ok(medida)
}

/// Mede cada objeto de uma pasta do acervo já instalada (`curadoria-acervo medir`): id e medida em mm,
/// já arredondada para 0,1 mm, que é o valor que vai para `medida_mm` no manifesto.
pub fn medir_pasta(pasta: &Path) -> Result<Vec<(String, [f64; 3])>, ErroAcervo> {
    let acervo = crate::pasta::Acervo::abrir(pasta)?;
    let mut medidas = Vec::new();
    for item in &acervo.manifesto().itens {
        if item.categoria != Categoria::Objeto {
            continue;
        }
        let bytes = acervo.ler_arquivo(&item.id, Papel::Objeto)?;
        let medida =
            medida_do_glb(&bytes).map_err(|motivo| curadoria(format!("{}: {motivo}", item.id)))?;
        medidas.push((item.id.clone(), arredondar_decimo(medida)));
    }
    Ok(medidas)
}

/// Caixa (mínimo e máximo) dos vértices dos triângulos da cena, em mm com Z para cima. Cada triângulo de cada
/// nó com malha passa pela matriz do eixo e da unidade, e depois pela matriz global do nó. Triângulo que o
/// editor descarta (coordenada não finita ou sem área) fica fora, como em `vista3d::caixa_da_decoracao`.
fn caixa_do_modelo(cena: &Cena) -> Option<([f64; 3], [f64; 3])> {
    let eixo = matriz_de_unidade_e_eixo(cena);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut algum = false;
    for no in &cena.nos {
        let Some(malha) = no.malha.and_then(|m| cena.malhas.get(m)) else {
            continue;
        };
        let matriz = multiplicar(&eixo, &no.matriz_global);
        for triangulo in &malha.triangulos {
            let tri = triangulo.posicoes.map(|p| transformar_ponto(&matriz, p));
            if triangulo_descartavel(&tri) {
                continue;
            }
            for ponto in tri {
                for (k, valor) in ponto.into_iter().enumerate() {
                    min[k] = min[k].min(valor);
                    max[k] = max[k].max(valor);
                }
            }
            algum = true;
        }
    }
    algum.then_some((min, max))
}

/// Triângulo que o editor não põe na cena: alguma coordenada não finita, ou sem área (o produto vetorial
/// das duas arestas tem quadrado menor que 1e-12). É o mesmo critério de `vista3d` (`de_sopa_alinhada`).
fn triangulo_descartavel(tri: &[[f64; 3]; 3]) -> bool {
    if tri.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
        return true;
    }
    let u = [0, 1, 2].map(|k| tri[1][k] - tri[0][k]);
    let v = [0, 1, 2].map(|k| tri[2][k] - tri[0][k]);
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    n.iter().map(|c| c * c).sum::<f64>() < 1e-12
}

/// Matriz (coluna-maior, 4x4) que leva o espaço do arquivo a mm com Z para cima. Igual à de
/// `vista3d::cena` (`matriz_de_unidade_e_eixo`): as colunas são as imagens de X, Y e Z do arquivo.
fn matriz_de_unidade_e_eixo(cena: &Cena) -> [f64; 16] {
    let s = cena.mm_por_unidade;
    let (ex, ey, ez) = match cena.eixo_para_cima {
        Eixo::Z => ([s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]),
        // Y para cima (glTF): (x, y, z) -> (x, -z, y).
        Eixo::Y => ([s, 0.0, 0.0], [0.0, 0.0, s], [0.0, -s, 0.0]),
        // X para cima: (x, y, z) -> (y, z, x).
        Eixo::X => ([0.0, 0.0, s], [s, 0.0, 0.0], [0.0, s, 0.0]),
    };
    [
        ex[0], ex[1], ex[2], 0.0, ey[0], ey[1], ey[2], 0.0, ez[0], ez[1], ez[2], 0.0, 0.0, 0.0,
        0.0, 1.0,
    ]
}

/// Produto de duas matrizes 4x4 coluna-maior (`a` depois de `b`), como em `vista3d::matematica`.
fn multiplicar(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut r = [0.0; 16];
    for coluna in 0..4 {
        for linha in 0..4 {
            let mut soma = 0.0;
            for k in 0..4 {
                soma += a[k * 4 + linha] * b[coluna * 4 + k];
            }
            r[coluna * 4 + linha] = soma;
        }
    }
    r
}

/// Ponto levado pela matriz 4x4 (com divisão por w quando w não é 1 nem 0), como em `vista3d::matematica`.
fn transformar_ponto(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    let x = m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12];
    let y = m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13];
    let z = m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14];
    let w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    if w != 1.0 && w != 0.0 {
        [x / w, y / w, z / w]
    } else {
        [x, y, z]
    }
}

/// Nome do laudo que a ferramenta `preparar-objeto` grava junto do objeto (não é um original).
const NOME_DO_LAUDO_DE_PREPARO: &str = "laudo.json";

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
        // O laudo de `preparar-objeto` fica na mesma pasta que o objeto: é relatório, não original.
        if nome == NOME_DO_LAUDO_DE_PREPARO {
            continue;
        }
        let meta = fs::symlink_metadata(&caminho).map_err(|erro| ErroAcervo::io(&caminho, erro))?;
        if !meta.is_file() {
            return Err(curadoria(format!(
                "item \"{id}\": {nome} não é um arquivo comum"
            )));
        }
        let papel = papel_do_nome(&nome).ok_or_else(|| {
            curadoria(format!(
                "item \"{id}\": arquivo de nome desconhecido {nome} (use cor, relevo, rugosidade, ceu, objeto, miniatura ou valores)"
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
        ("miniatura", "jpg" | "jpeg" | "png") => Some(Papel::Miniatura),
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
