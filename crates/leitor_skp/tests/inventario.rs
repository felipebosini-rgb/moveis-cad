//! Inventário de um .skp: de que é feito o peso do arquivo (geometria, texturas, miniaturas ou resto),
//! quantas peças se repetem no modelo, o que está guardado sem uso ou oculto, e o tamanho das imagens
//! dos materiais. Só mede: não muda o programa.
//!
//! O que sai é número e categoria. Nunca sai nome, id, etiqueta, caminho nem texto do arquivo.
//!
//! Como rodar:
//! - `cargo test -p leitor_skp --locked --test inventario`: roda sempre, com um .skp sintético.
//! - Arquivos reais (sem `LEITOR_SKP_REAIS` o teste escreve NÃO RODOU e passa):
//!   `LEITOR_SKP_REAIS=<pasta> LEITOR_SKP_RELATORIO=<arquivo.md> cargo test --release -p leitor_skp --locked --test inventario -- --ignored --nocapture inventario_dos_reais`
//!
//! Cada arquivo real roda em processo filho, como em `memoria.rs`. Se um filho cai, o pai escreve
//! `real-N: o processo caiu (sem memória?)`, segue para o próximo e reprova no fim. Arquivo que não
//! entra (não abre, ou tem ciclo) também reprova no fim, depois de o relatório ser gravado.

mod comum;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use comum::listar_skp;
use comum::medicao::gravar;
use openskp::ParseOptions;
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{VffCreateOptions, VffTextureOptions, create_vff};
use openskp::model::{Definition, Face, Instance, SkpModel};

const MIB: u64 = 1024 * 1024;
const LIMITE_IMAGEM: u64 = 32 * MIB;
const LIMITE_TOTAL_IMAGENS: u64 = 256 * MIB;
const LIMITE_PIXELS: u32 = 2048;
const ASSINATURA_PNG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const INICIO_JPEG: &[u8] = &[0xFF, 0xD8];
const EXTENSOES_TEXTURA: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".bmp", ".gif", ".tif", ".tiff", ".tga", ".webp",
];

/// Bytes compactados e descompactados, somados das entradas do ZIP (pastas não contam).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Peso {
    pub comprimido: u64,
    pub descomprimido: u64,
}

/// Peso de cada parte do arquivo.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PesoPorParte {
    pub geometria: Peso,
    pub texturas: Peso,
    pub miniaturas: Peso,
    pub resto: Peso,
}

/// Quantas peças usadas se repetem de cada jeito no modelo aberto.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Faixas {
    pub uma: u64,
    pub de_2_a_9: u64,
    pub de_10_a_99: u64,
    pub de_100_ou_mais: u64,
}

/// Imagens dos materiais. Imagem igual em dois materiais conta uma vez em tudo, menos em
/// `materiais_com_imagem`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imagens {
    /// Imagens diferentes, por conteúdo.
    pub diferentes: u64,
    /// Materiais que usam alguma imagem.
    pub materiais_com_imagem: u64,
    /// Bytes só das imagens diferentes.
    pub bytes: u64,
    /// Maior imagem diferente, em bytes.
    pub maior_bytes: u64,
    /// Imagens diferentes acima de 32 MiB.
    pub acima_de_32_mib: u64,
    /// A soma das imagens diferentes passa de 256 MiB.
    pub soma_passa_256_mib: bool,
    pub png: u64,
    pub jpeg: u64,
    /// Nem PNG nem JPEG.
    pub outros: u64,
    /// PNG ou JPEG com cabeçalho ilegível.
    pub sem_medida: u64,
    /// A maior imagem medida, pela área (largura, altura), em pixels.
    pub maior_medida: Option<(u32, u32)>,
    /// Imagens diferentes com algum lado acima de 2048 pixels.
    pub passam_de_2048: u64,
}

#[derive(Debug, PartialEq)]
pub struct Inventario {
    pub formato_classico: bool,
    pub peso: PesoPorParte,
    pub pecas: u64,
    pub pecas_usadas: u64,
    pub pecas_nao_usadas: u64,
    pub faces_nao_usadas: u64,
    /// Instâncias da raiz e das peças usadas cujo `ref_idx` é vazio ou não existe.
    pub instancias_sem_peca: u64,
    pub faixas: Faixas,
    /// Faces da raiz mais faces de cada peça usada, uma vez cada.
    pub faces_guardadas: u64,
    /// Faces da raiz mais faces de cada peça usada vezes as cópias no modelo.
    pub faces_no_modelo: u64,
    /// Faces do modelo aberto que aparecem: sem marcador de oculta, fora de instância oculta e de
    /// etiqueta desligada.
    pub faces_visiveis_no_modelo: u64,
    /// `faces_no_modelo` menos `faces_visiveis_no_modelo`.
    pub faces_ocultas_no_modelo: u64,
    /// As 10 peças usadas mais pesadas por faces x cópias, como (faces, cópias).
    pub mais_pesadas: Vec<(u64, u64)>,
    /// Instâncias ocultas (marcador de oculto) na raiz e nas peças usadas, contadas uma vez cada.
    pub instancias_ocultas: u64,
    /// Faces com o marcador de oculta, na raiz e nas peças usadas, contadas uma vez cada.
    pub faces_ocultas: u64,
    pub imagens: Imagens,
}

#[derive(Clone, Copy)]
enum Parte {
    Geometria,
    Textura,
    Miniatura,
    Resto,
}

fn classificar(nome: &str) -> Parte {
    let minusculo = nome.to_ascii_lowercase();
    if nome == "model.dat" {
        Parte::Geometria
    } else if nome.starts_with("materials/")
        && EXTENSOES_TEXTURA.iter().any(|e| minusculo.ends_with(*e))
    {
        Parte::Textura
    } else if nome.starts_with("thumbnails/") || nome.starts_with("scene_thumbnails/") {
        Parte::Miniatura
    } else {
        Parte::Resto
    }
}

/// Peso por parte, pelo nome das entradas do ZIP que começa no primeiro `PK\x03\x04`. `None` quando
/// não há ZIP legível: formato clássico, e o peso por parte não é medido.
fn peso_por_parte(bytes: &[u8]) -> Result<Option<PesoPorParte>, String> {
    let Some(inicio) = bytes.windows(4).position(|j| j == b"PK\x03\x04") else {
        return Ok(None);
    };
    let Ok(zip) = openskp::zip::ZipArchive::new(&bytes[inicio..]) else {
        return Ok(None);
    };
    let mut peso = PesoPorParte::default();
    for i in 0..zip.len() {
        let indice = u32::try_from(i).map_err(|_| "ZIP grande demais".to_string())?;
        let entrada = zip
            .stat(indice)
            .map_err(|_| "entrada do ZIP ilegível".to_string())?;
        if entrada.is_directory {
            continue;
        }
        let alvo = match classificar(&entrada.filename_str()) {
            Parte::Geometria => &mut peso.geometria,
            Parte::Textura => &mut peso.texturas,
            Parte::Miniatura => &mut peso.miniaturas,
            Parte::Resto => &mut peso.resto,
        };
        alvo.comprimido = alvo.comprimido.saturating_add(entrada.comp_size);
        alvo.descomprimido = alvo.descomprimido.saturating_add(entrada.uncomp_size);
    }
    Ok(Some(peso))
}

/// Peças que as instâncias de `dono` apontam, com a visibilidade de cada instância. Instância sem
/// peça válida (vazia ou inexistente) fica de fora.
fn arestas(modelo: &SkpModel, dono: &Definition, desligadas: &BTreeSet<&str>) -> Vec<(i64, bool)> {
    dono.instances
        .iter()
        .filter_map(|i| {
            let id = i.ref_idx.filter(|id| modelo.definitions.contains_key(id))?;
            Some((id, instancia_visivel(i, desligadas)))
        })
        .collect()
}

/// Nomes das etiquetas desligadas. A etiqueta é guardada pelo nome, em instância e em face.
fn etiquetas_desligadas(modelo: &SkpModel) -> BTreeSet<&str> {
    modelo
        .layers
        .iter()
        .filter(|l| l.hidden)
        .map(|l| l.name.as_str())
        .collect()
}

fn instancia_visivel(inst: &Instance, desligadas: &BTreeSet<&str>) -> bool {
    !inst.hidden && !desligadas.contains(inst.layer.as_str())
}

/// Faces de uma peça (ou da raiz) que aparecem: sem marcador de oculta e com etiqueta ligada.
fn faces_visiveis(def: &Definition, desligadas: &BTreeSet<&str>) -> u64 {
    def.faces
        .values()
        .filter(|f| !f.hidden && !desligadas.contains(f.layer.as_str()))
        .count() as u64
}

/// Definições alcançáveis a partir das instâncias da raiz (busca iterativa, com visitados).
fn alcancaveis(modelo: &SkpModel) -> BTreeSet<i64> {
    let mut vistos = BTreeSet::new();
    let mut pilha: Vec<i64> = arestas(modelo, modelo.root(), &BTreeSet::new())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    while let Some(id) = pilha.pop() {
        if !vistos.insert(id) {
            continue;
        }
        if let Some(def) = modelo.definitions.get(&id) {
            pilha.extend(
                arestas(modelo, def, &BTreeSet::new())
                    .into_iter()
                    .map(|(filho, _)| filho),
            );
        }
    }
    vistos
}

/// Ordem topológica (Kahn) das peças alcançáveis, do dono para a peça. Se sobra peça fora da ordem,
/// há ciclo.
fn ordem_topologica(modelo: &SkpModel, alcance: &BTreeSet<i64>) -> Result<Vec<i64>, String> {
    let mut entradas: BTreeMap<i64, usize> = alcance.iter().map(|&id| (id, 0)).collect();
    for &id in alcance {
        if let Some(def) = modelo.definitions.get(&id) {
            for (filho, _) in arestas(modelo, def, &BTreeSet::new()) {
                *entradas.entry(filho).or_default() += 1;
            }
        }
    }
    let mut fila: Vec<i64> = alcance
        .iter()
        .copied()
        .filter(|id| entradas[id] == 0)
        .collect();
    let mut ordem = Vec::with_capacity(alcance.len());
    while let Some(id) = fila.pop() {
        ordem.push(id);
        if let Some(def) = modelo.definitions.get(&id) {
            for (filho, _) in arestas(modelo, def, &BTreeSet::new()) {
                let e = entradas.entry(filho).or_default();
                *e = e.saturating_sub(1);
                if *e == 0 {
                    fila.push(filho);
                }
            }
        }
    }
    if ordem.len() != alcance.len() {
        return Err("ciclo".to_string());
    }
    Ok(ordem)
}

/// Cópias de cada peça alcançável no modelo aberto. `todas` conta cada instância; `visiveis` só as
/// que passam por instância visível a partir de dono visível.
struct Copias {
    todas: BTreeMap<i64, u64>,
    visiveis: BTreeMap<i64, u64>,
}

/// A raiz vale 1 cópia (visível) e cada instância soma as cópias do dono. Erro se há ciclo.
fn contar_copias(
    modelo: &SkpModel,
    alcance: &BTreeSet<i64>,
    desligadas: &BTreeSet<&str>,
) -> Result<Copias, String> {
    let ordem = ordem_topologica(modelo, alcance)?;
    let mut todas: BTreeMap<i64, u64> = alcance.iter().map(|&id| (id, 0)).collect();
    let mut visiveis = todas.clone();
    for (filho, visivel) in arestas(modelo, modelo.root(), desligadas) {
        *todas.entry(filho).or_default() += 1;
        if visivel {
            *visiveis.entry(filho).or_default() += 1;
        }
    }
    for id in ordem {
        let Some(def) = modelo.definitions.get(&id) else {
            continue;
        };
        let (copias_do_dono, visiveis_do_dono) = (todas[&id], visiveis[&id]);
        for (filho, visivel) in arestas(modelo, def, desligadas) {
            let t = todas.entry(filho).or_default();
            *t = t.saturating_add(copias_do_dono);
            if visivel {
                let v = visiveis.entry(filho).or_default();
                *v = v.saturating_add(visiveis_do_dono);
            }
        }
    }
    Ok(Copias { todas, visiveis })
}

/// Largura e altura de um PNG, pelo cabeçalho IHDR (bytes 16 a 24, big-endian).
fn medida_png(dados: &[u8]) -> Option<(u32, u32)> {
    if !dados.starts_with(ASSINATURA_PNG) || dados.len() < 24 {
        return None;
    }
    let largura = u32::from_be_bytes(dados[16..20].try_into().ok()?);
    let altura = u32::from_be_bytes(dados[20..24].try_into().ok()?);
    Some((largura, altura))
}

/// Largura e altura de um JPEG, pelo primeiro marcador de quadro (SOF). Nunca indexa fora: tudo
/// passa por `get`, e cabeçalho cortado vira `None`.
fn medida_jpeg(dados: &[u8]) -> Option<(u32, u32)> {
    if dados.get(..2)? != INICIO_JPEG {
        return None;
    }
    let mut pos = 2usize;
    loop {
        if *dados.get(pos)? != 0xFF {
            return None;
        }
        while dados.get(pos) == Some(&0xFF) {
            pos += 1;
        }
        let marcador = *dados.get(pos)?;
        pos += 1;
        // Marcadores sem tamanho: TEM, RST0 a RST7, SOI e EOI.
        if matches!(marcador, 0x01 | 0xD0..=0xD9) {
            continue;
        }
        let tamanho = u16::from_be_bytes([*dados.get(pos)?, *dados.get(pos + 1)?]) as usize;
        if tamanho < 2 {
            return None;
        }
        // SOF: C0 a CF, menos C4 (DHT), C8 (JPG) e CC (DAC). Altura e largura ficam no segmento.
        if matches!(marcador, 0xC0..=0xCF) && !matches!(marcador, 0xC4 | 0xC8 | 0xCC) {
            let altura = u16::from_be_bytes([*dados.get(pos + 3)?, *dados.get(pos + 4)?]);
            let largura = u16::from_be_bytes([*dados.get(pos + 5)?, *dados.get(pos + 6)?]);
            return Some((u32::from(largura), u32::from(altura)));
        }
        // DA (início dos dados da imagem) vem antes de qualquer quadro legível: sem medida.
        if marcador == 0xDA {
            return None;
        }
        pos += tamanho;
    }
}

fn imagens(modelo: &SkpModel) -> Imagens {
    let lista: Vec<&[u8]> = modelo
        .materials
        .iter()
        .filter_map(|m| m.texture.as_ref()?.data.as_deref())
        .collect();
    contar_imagens(&lista)
}

/// Conta as imagens de uma lista, com uma entrada por material que usa imagem. Imagem igual conta
/// uma vez, por conteúdo.
fn contar_imagens(lista: &[&[u8]]) -> Imagens {
    let mut im = Imagens {
        materiais_com_imagem: lista.len() as u64,
        ..Default::default()
    };
    let distintas: BTreeSet<&[u8]> = lista.iter().copied().collect();
    im.diferentes = distintas.len() as u64;
    for dados in distintas {
        let tamanho = dados.len() as u64;
        im.bytes = im.bytes.saturating_add(tamanho);
        im.maior_bytes = im.maior_bytes.max(tamanho);
        if tamanho > LIMITE_IMAGEM {
            im.acima_de_32_mib += 1;
        }
        let medida = if dados.starts_with(ASSINATURA_PNG) {
            im.png += 1;
            medida_png(dados)
        } else if dados.starts_with(INICIO_JPEG) {
            im.jpeg += 1;
            medida_jpeg(dados)
        } else {
            im.outros += 1;
            continue;
        };
        match medida {
            Some((largura, altura)) => {
                if largura > LIMITE_PIXELS || altura > LIMITE_PIXELS {
                    im.passam_de_2048 += 1;
                }
                let area = u64::from(largura) * u64::from(altura);
                let maior = im
                    .maior_medida
                    .map_or(0, |(l, a)| u64::from(l) * u64::from(a));
                if im.maior_medida.is_none() || area > maior {
                    im.maior_medida = Some((largura, altura));
                }
            }
            None => im.sem_medida += 1,
        }
    }
    im.soma_passa_256_mib = im.bytes > LIMITE_TOTAL_IMAGENS;
    im
}

/// Inventário de um .skp. Erro é só uma categoria, sem texto do arquivo.
pub fn inventario(bytes: &[u8]) -> Result<Inventario, String> {
    let modelo = openskp::parse_skp(bytes, &ParseOptions::default())
        .map_err(|_| "a OpenSKP não abriu o arquivo".to_string())?;
    analisar(&modelo, peso_por_parte(bytes)?)
}

/// Conta o inventário de um modelo já aberto. `peso` é `None` no formato clássico.
fn analisar(modelo: &SkpModel, peso: Option<PesoPorParte>) -> Result<Inventario, String> {
    let formato_classico = peso.is_none();
    let peso = peso.unwrap_or_default();

    let raiz = modelo.root();
    let desligadas = etiquetas_desligadas(modelo);
    let alcance = alcancaveis(modelo);
    let copias = contar_copias(modelo, &alcance, &desligadas)?;

    // A raiz e cada peça usada, uma vez cada: instâncias e faces ocultas, instâncias sem peça.
    let donos: Vec<&Definition> = std::iter::once(raiz)
        .chain(alcance.iter().filter_map(|id| modelo.definitions.get(id)))
        .collect();
    let mut instancias_sem_peca = 0u64;
    let mut instancias_ocultas = 0u64;
    let mut faces_ocultas = 0u64;
    for dono in &donos {
        for inst in &dono.instances {
            if inst.hidden {
                instancias_ocultas += 1;
            }
            if inst
                .ref_idx
                .filter(|id| modelo.definitions.contains_key(id))
                .is_none()
            {
                instancias_sem_peca += 1;
            }
        }
        faces_ocultas += dono.faces.values().filter(|f| f.hidden).count() as u64;
    }

    let pecas = modelo.definitions.len() as u64;
    let pecas_usadas = alcance.len() as u64;
    let pecas_nao_usadas = pecas.saturating_sub(pecas_usadas);
    let mut faces_nao_usadas = 0u64;
    for (id, def) in &modelo.definitions {
        if !alcance.contains(id) {
            faces_nao_usadas += def.faces.len() as u64;
        }
    }

    let faces_raiz = raiz.faces.len() as u64;
    let mut faces_guardadas = faces_raiz;
    let mut faces_no_modelo = faces_raiz;
    let mut faces_visiveis_no_modelo = faces_visiveis(raiz, &desligadas);
    let mut ranking: Vec<(u64, u64, i64)> = Vec::new();
    let mut faixas = Faixas::default();
    for id in &alcance {
        let Some(def) = modelo.definitions.get(id) else {
            continue;
        };
        let faces = def.faces.len() as u64;
        let c = copias.todas[id];
        let v = copias.visiveis[id];
        faces_guardadas = faces_guardadas.saturating_add(faces);
        faces_no_modelo = faces_no_modelo.saturating_add(faces.saturating_mul(c));
        faces_visiveis_no_modelo = faces_visiveis_no_modelo
            .saturating_add(faces_visiveis(def, &desligadas).saturating_mul(v));
        ranking.push((faces, c, *id));
        match c {
            0 => {}
            1 => faixas.uma += 1,
            2..=9 => faixas.de_2_a_9 += 1,
            10..=99 => faixas.de_10_a_99 += 1,
            _ => faixas.de_100_ou_mais += 1,
        }
    }
    ranking.sort_by_key(|&(f, c, id)| (std::cmp::Reverse(f.saturating_mul(c)), id));
    let mais_pesadas = ranking.iter().take(10).map(|&(f, c, _)| (f, c)).collect();
    let faces_ocultas_no_modelo = faces_no_modelo.saturating_sub(faces_visiveis_no_modelo);

    Ok(Inventario {
        formato_classico,
        peso,
        pecas,
        pecas_usadas,
        pecas_nao_usadas,
        faces_nao_usadas,
        instancias_sem_peca,
        faixas,
        faces_guardadas,
        faces_no_modelo,
        faces_visiveis_no_modelo,
        faces_ocultas_no_modelo,
        mais_pesadas,
        instancias_ocultas,
        faces_ocultas,
        imagens: imagens(modelo),
    })
}

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / MIB as f64)
}

fn porcento(parte: u64, todo: u64) -> String {
    if todo == 0 {
        "-".to_string()
    } else {
        format!("{:.1}%", parte as f64 * 100.0 / todo as f64)
    }
}

/// Tabela Markdown do inventário. Só número e categoria: nada de nome, id ou texto do arquivo.
pub fn texto(inv: &Inventario) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "| Item | Valor |");
    let _ = writeln!(s, "|---|---|");
    let p = &inv.peso;
    let linha_peso = |nome: &str, x: Peso| {
        if inv.formato_classico {
            format!("| {nome} (compactado / descompactado) | - / - |\n")
        } else {
            format!(
                "| {nome} (compactado / descompactado) | {} MB / {} MB |\n",
                mb(x.comprimido),
                mb(x.descomprimido)
            )
        }
    };
    s.push_str(&linha_peso("Geometria (model.dat)", p.geometria));
    s.push_str(&linha_peso("Texturas", p.texturas));
    s.push_str(&linha_peso("Miniaturas", p.miniaturas));
    s.push_str(&linha_peso("Resto", p.resto));
    let _ = writeln!(s, "| Peças definidas no arquivo | {} |", inv.pecas);
    let _ = writeln!(
        s,
        "| Peças usadas (alcançáveis da raiz) | {} |",
        inv.pecas_usadas
    );
    let _ = writeln!(
        s,
        "| Peças sem uso | {} (faces delas, sem contar o verso: {}) |",
        inv.pecas_nao_usadas, inv.faces_nao_usadas
    );
    let _ = writeln!(
        s,
        "| Instâncias sem peça válida (ref vazia ou inexistente) | {} |",
        inv.instancias_sem_peca
    );
    let _ = writeln!(
        s,
        "| Peças usadas com 1 cópia no modelo | {} |",
        inv.faixas.uma
    );
    let _ = writeln!(
        s,
        "| Peças usadas com 2 a 9 cópias no modelo | {} |",
        inv.faixas.de_2_a_9
    );
    let _ = writeln!(
        s,
        "| Peças usadas com 10 a 99 cópias no modelo | {} |",
        inv.faixas.de_10_a_99
    );
    let _ = writeln!(
        s,
        "| Peças usadas com 100 ou mais cópias no modelo | {} |",
        inv.faixas.de_100_ou_mais
    );
    let _ = writeln!(
        s,
        "| Faces guardadas (cada peça uma vez, sem contar o verso) | {} |",
        inv.faces_guardadas
    );
    let _ = writeln!(
        s,
        "| Faces no modelo aberto (com as cópias, sem contar o verso) | {} |",
        inv.faces_no_modelo
    );
    let _ = writeln!(
        s,
        "| Faces que aparecem no modelo aberto (com as cópias, sem contar o verso) | {} |",
        inv.faces_visiveis_no_modelo
    );
    let _ = writeln!(
        s,
        "| Faces ocultas no modelo: marcador de oculta, instância oculta ou etiqueta desligada (com as cópias) | {} de {} ({}) |",
        inv.faces_ocultas_no_modelo,
        inv.faces_no_modelo,
        porcento(inv.faces_ocultas_no_modelo, inv.faces_no_modelo)
    );
    for (n, (faces, copias)) in inv.mais_pesadas.iter().enumerate() {
        let _ = writeln!(
            s,
            "| Peça pesada {}: faces x cópias no modelo | {} x {} |",
            n + 1,
            faces,
            copias
        );
    }
    let _ = writeln!(
        s,
        "| Instâncias ocultas (raiz e peças usadas, cada peça uma vez) | {} |",
        inv.instancias_ocultas
    );
    let _ = writeln!(
        s,
        "| Faces com marcador de oculta (raiz e peças usadas, cada peça uma vez, sem contar o verso) | {} |",
        inv.faces_ocultas
    );
    let im = &inv.imagens;
    let _ = writeln!(
        s,
        "| Imagens diferentes dos materiais (igual conta uma vez) | {} |",
        im.diferentes
    );
    let _ = writeln!(
        s,
        "| Materiais que usam imagem | {} |",
        im.materiais_com_imagem
    );
    let _ = writeln!(s, "| Bytes das imagens diferentes | {} MB |", mb(im.bytes));
    let _ = writeln!(
        s,
        "| Maior imagem diferente em bytes | {} MB |",
        mb(im.maior_bytes)
    );
    let _ = writeln!(
        s,
        "| Imagens diferentes acima de 32 MB | {} |",
        im.acima_de_32_mib
    );
    let _ = writeln!(
        s,
        "| Soma das imagens diferentes passa de 256 MB | {} |",
        if im.soma_passa_256_mib { "sim" } else { "não" }
    );
    let _ = writeln!(
        s,
        "| Imagens diferentes por formato (PNG / JPEG / outros) | {} / {} / {} |",
        im.png, im.jpeg, im.outros
    );
    let _ = writeln!(
        s,
        "| PNG ou JPEG sem medida (cabeçalho ilegível) | {} |",
        im.sem_medida
    );
    match im.maior_medida {
        Some((l, a)) => {
            let _ = writeln!(
                s,
                "| Maior imagem em pixels (largura x altura) | {l} x {a} |"
            );
        }
        None => {
            let _ = writeln!(s, "| Maior imagem em pixels (largura x altura) | - |");
        }
    }
    let _ = writeln!(
        s,
        "| Imagens diferentes com lado acima de 2048 px | {} |",
        im.passam_de_2048
    );
    if inv.formato_classico {
        s.push_str("\nformato clássico: peso por parte não medido\n");
    }
    s
}

fn escrever_stderr(texto: &str) {
    std::io::stderr()
        .write_all(texto.as_bytes())
        .expect("escrever no stderr");
}

/// Roda um teste deste binário num processo filho e devolve as linhas da tabela (e o aviso de
/// formato clássico ou de arquivo que não entrou). `None` se o filho saiu com erro (caiu, sem memória).
fn linhas_do_filho(executavel: &Path, teste: &str, variaveis: &[(&str, &OsStr)]) -> Option<String> {
    let mut comando = std::process::Command::new(executavel);
    comando.args([
        teste,
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
    ]);
    for (nome, valor) in variaveis {
        comando.env(nome, valor);
    }
    let saida = comando
        .output()
        .expect("abrir o processo filho do inventário");
    if !saida.status.success() {
        return None;
    }
    let texto = format!(
        "{}{}",
        String::from_utf8_lossy(&saida.stdout),
        String::from_utf8_lossy(&saida.stderr)
    );
    let mut partes = String::new();
    for linha in texto.lines().filter(|l| {
        l.starts_with('|') || l.contains("formato clássico") || l.contains("não entrou")
    }) {
        partes.push_str(linha);
        partes.push('\n');
    }
    Some(partes)
}

/// Quadrado de 10 x 10 polegadas no plano Z = 0, com canto em `x`.
fn quadrado(x: f64) -> [[f64; 3]; 4] {
    [
        [x, 0.0, 0.0],
        [x + 10.0, 0.0, 0.0],
        [x + 10.0, 10.0, 0.0],
        [x, 10.0, 0.0],
    ]
}

/// Um .skp VFF com este cenário: peça A (3 faces; a primeira com a textura PNG), peça B (2 faces e 4
/// instâncias de A), peça C (7 faces, sem uso). A raiz tem 1 face, 5 instâncias de B e 1 de A. Os nomes
/// são marcantes de propósito: o texto do inventário não pode sair com eles.
fn gerar_cenario() -> Vec<u8> {
    let png = comum::png_de_madeira();
    // Semente e horas fixas: o arquivo sai igual em todas as rodadas.
    let opcoes = VffCreateOptions {
        guid_seed: Some(1),
        save_time: Some(1_700_000_000),
        definition_time: Some(1_700_000_000),
        ..Default::default()
    };
    let mut b = create_vff(opcoes).expect("criar o gerador de .skp");
    let madeira = b
        .add_texture_material_bytes(
            "SEGREDO_MATERIAL",
            &png,
            &VffTextureOptions {
                image_name: Some("madeira.png".into()),
                filename: Some("madeira.png".into()),
                ..Default::default()
            },
        )
        .expect("adicionar a textura");
    // As definições vêm antes de quem as usa, e antes das faces da raiz (o escritor recusa a ordem inversa).
    let a = {
        let mut d = b
            .add_component_definition("SEGREDO_A", &DefinitionOptions::default())
            .expect("definição A");
        for k in 0..3 {
            let material = if k == 0 { Some(madeira) } else { None };
            d.add_face(
                &quadrado(k as f64 * 20.0),
                &FaceOptions {
                    material,
                    ..Default::default()
                },
            )
            .expect("face de A");
        }
        d.close().expect("fechar A")
    };
    let bh = {
        let mut d = b
            .add_component_definition("SEGREDO_B", &DefinitionOptions::default())
            .expect("definição B");
        for k in 0..2 {
            d.add_face(&quadrado(k as f64 * 20.0), &FaceOptions::default())
                .expect("face de B");
        }
        for j in 0..4 {
            d.add_instance(
                &a,
                &InstanceOptions {
                    translation: [j as f64 * 100.0, 0.0, 0.0],
                    ..Default::default()
                },
            )
            .expect("instância de A dentro de B");
        }
        d.close().expect("fechar B")
    };
    {
        let mut d = b
            .add_component_definition("SEGREDO_C", &DefinitionOptions::default())
            .expect("definição C");
        for k in 0..7 {
            d.add_face(&quadrado(k as f64 * 20.0), &FaceOptions::default())
                .expect("face de C");
        }
        d.close().expect("fechar C");
    }
    b.add_face(&quadrado(0.0), &FaceOptions::default())
        .expect("face da raiz");
    for j in 0..5 {
        b.add_instance(
            &bh,
            &InstanceOptions {
                translation: [j as f64 * 1000.0, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("instância de B na raiz");
    }
    b.add_instance(&a, &InstanceOptions::default())
        .expect("instância de A na raiz");
    b.to_bytes().expect("gerar os bytes do .skp")
}

/// O cenário já aberto pela OpenSKP, para os testes que mudam o modelo em memória.
fn modelo_do_cenario() -> SkpModel {
    openskp::parse_skp(&gerar_cenario(), &ParseOptions::default()).expect("abrir o cenário")
}

/// Peça com `n` faces vazias (só o que o inventário lê).
fn peca_com_faces(n: i64) -> Definition {
    let mut d = Definition::default();
    for k in 1..=n {
        d.faces.insert(k, Face::default());
    }
    d
}

fn instancia(ref_idx: Option<i64>) -> Instance {
    Instance {
        ref_idx,
        ..Default::default()
    }
}

#[test]
fn inventario_do_cenario_bate_com_a_conta() {
    let inv = inventario(&gerar_cenario()).expect("o cenário tem de abrir");
    assert!(!inv.formato_classico, "o cenário é VFF, com ZIP");
    assert_eq!(inv.pecas, 3, "peças no arquivo");
    assert_eq!(inv.pecas_usadas, 2, "peças usadas (A e B)");
    assert_eq!(inv.pecas_nao_usadas, 1, "peças sem uso (C)");
    assert_eq!(inv.faces_nao_usadas, 7, "faces da peça sem uso");
    assert_eq!(inv.instancias_sem_peca, 0);
    // A = 4 x 5 + 1 = 21 cópias; B = 5 cópias.
    assert_eq!(inv.faces_guardadas, 1 + 3 + 2, "cada peça uma vez");
    assert_eq!(
        inv.faces_no_modelo,
        1 + 3 * 21 + 2 * 5,
        "faces com as cópias"
    );
    assert_eq!(inv.mais_pesadas, vec![(3, 21), (2, 5)]);
    assert_eq!(
        inv.faixas,
        Faixas {
            uma: 0,
            de_2_a_9: 1,
            de_10_a_99: 1,
            de_100_ou_mais: 0,
        }
    );
    assert!(inv.peso.geometria.comprimido > 0 && inv.peso.geometria.descomprimido > 0);
    assert!(inv.peso.texturas.comprimido > 0 && inv.peso.texturas.descomprimido > 0);
    assert_eq!(inv.instancias_ocultas, 0);
    assert_eq!(inv.faces_ocultas, 0);
    assert_eq!(inv.faces_visiveis_no_modelo, 74, "nada oculto no cenário");
    assert_eq!(inv.faces_ocultas_no_modelo, 0);
    assert_eq!(inv.imagens.diferentes, 1, "uma imagem diferente");
    assert_eq!(
        inv.imagens.materiais_com_imagem, 1,
        "um material com imagem"
    );
    assert_eq!(inv.imagens.png, 1);
    assert_eq!(
        inv.imagens.maior_medida,
        medida_png(&comum::png_de_madeira()),
        "largura e altura da imagem"
    );
    assert_eq!(inv.imagens.maior_medida, Some((16, 16)));
    assert_eq!(inv.imagens.sem_medida, 0);
}

#[test]
fn o_texto_nao_traz_nome() {
    let inv = inventario(&gerar_cenario()).expect("o cenário tem de abrir");
    let tabela = texto(&inv);
    assert!(tabela.contains('|'), "o texto é uma tabela Markdown");
    assert!(
        !tabela.contains("SEGREDO"),
        "o texto trouxe nome do arquivo"
    );
    assert!(
        !tabela.contains("madeira"),
        "o texto trouxe nome de textura"
    );
}

/// Arquivo que não é um .skp vira erro, sem pânico.
#[test]
fn arquivo_ruim_da_erro() {
    assert!(inventario(b"nada").is_err());
    assert!(inventario(&[]).is_err());
}

#[test]
fn ciclo_da_erro() {
    let mut m = modelo_do_cenario();
    let alcance = alcancaveis(&m);
    let id_a = alcance
        .iter()
        .copied()
        .find(|id| m.definitions[id].faces.len() == 3)
        .expect("peça A");
    let id_b = alcance
        .iter()
        .copied()
        .find(|id| m.definitions[id].faces.len() == 2)
        .expect("peça B");
    // A passa a apontar para B, que já aponta para A: ciclo.
    m.definitions
        .get_mut(&id_a)
        .expect("A no modelo")
        .instances
        .push(instancia(Some(id_b)));
    assert_eq!(analisar(&m, None).unwrap_err(), "ciclo");
}

#[test]
fn instancias_sem_peca_conta_as_duas() {
    let mut m = modelo_do_cenario();
    m.root_mut().instances.push(instancia(None));
    m.root_mut().instances.push(instancia(Some(999_999)));
    let inv = analisar(&m, None).expect("o modelo tem de passar");
    assert_eq!(inv.instancias_sem_peca, 2);
}

/// Peça P com 10 faces e 3 instâncias (uma com marcador de oculta, uma em etiqueta desligada, uma
/// visível); raiz com 2 faces, uma oculta. No modelo: 2 + 3 x 10 = 32 faces, e 21 ocultas.
#[test]
fn oculto_conta_instancia_oculta_e_etiqueta_desligada() {
    let mut m = SkpModel::default();
    m.layers.push(openskp::model::Layer {
        name: "ETIQUETA_SECRETA".into(),
        hidden: true,
        ..Default::default()
    });
    m.definitions.insert(10, peca_com_faces(10));
    {
        let raiz = m.root_mut();
        raiz.faces.insert(1, Face::default());
        raiz.faces.insert(
            2,
            Face {
                hidden: true,
                ..Default::default()
            },
        );
        raiz.instances.push(Instance {
            ref_idx: Some(10),
            hidden: true,
            ..Default::default()
        });
        raiz.instances.push(Instance {
            ref_idx: Some(10),
            layer: "ETIQUETA_SECRETA".into(),
            ..Default::default()
        });
        raiz.instances.push(instancia(Some(10)));
    }
    let inv = analisar(&m, None).expect("o modelo tem de passar");
    assert_eq!(inv.faces_no_modelo, 32);
    assert_eq!(inv.faces_ocultas_no_modelo, 21);
    assert_eq!(inv.faces_visiveis_no_modelo, 11);
    assert_eq!(inv.instancias_ocultas, 1);
}

/// Peça Q (4 faces) com instância visível dentro da peça P (10 faces), e P oculta na raiz. Q só aparece
/// dentro de P oculta: as faces dela contam como ocultas. No modelo: 10 + 4 = 14 faces, todas ocultas.
#[test]
fn peca_visivel_dentro_de_peca_oculta_conta_oculta() {
    let mut m = SkpModel::default();
    m.definitions.insert(10, peca_com_faces(10));
    m.definitions.insert(20, peca_com_faces(4));
    m.definitions
        .get_mut(&10)
        .expect("a peça P foi inserida")
        .instances
        .push(instancia(Some(20)));
    m.root_mut().instances.push(Instance {
        ref_idx: Some(10),
        hidden: true,
        ..Default::default()
    });
    let inv = analisar(&m, None).expect("o modelo tem de passar");
    assert_eq!(inv.faces_no_modelo, 14);
    assert_eq!(inv.faces_visiveis_no_modelo, 0);
    assert_eq!(inv.faces_ocultas_no_modelo, 14);
}

/// Raiz com 3 faces, uma numa etiqueta desligada e sem marcador de oculta: a face conta como oculta, e o
/// marcador não entra. No modelo: 3 faces, 2 visíveis e 1 oculta.
#[test]
fn etiqueta_desligada_na_face_conta_oculta() {
    let mut m = SkpModel::default();
    m.layers.push(openskp::model::Layer {
        name: "ETIQUETA_SECRETA".into(),
        hidden: true,
        ..Default::default()
    });
    {
        let raiz = m.root_mut();
        raiz.faces.insert(1, Face::default());
        raiz.faces.insert(2, Face::default());
        raiz.faces.insert(
            3,
            Face {
                layer: "ETIQUETA_SECRETA".into(),
                ..Default::default()
            },
        );
    }
    let inv = analisar(&m, None).expect("o modelo tem de passar");
    assert_eq!(inv.faces_no_modelo, 3);
    assert_eq!(inv.faces_visiveis_no_modelo, 2);
    assert_eq!(inv.faces_ocultas_no_modelo, 1);
    assert_eq!(inv.faces_ocultas, 0);
}

/// JPEG 64 x 32 montado à mão: FF D8, APP0 de 4 bytes, SOF0 de 11 bytes (altura 32, largura 64).
const JPEG_64_X_32: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x20, 0x00,
    0x40, 0x01, 0x01, 0x11, 0x00,
];

#[test]
fn jpeg_mede_largura_e_altura() {
    assert_eq!(medida_jpeg(JPEG_64_X_32), Some((64, 32)));
    assert_eq!(
        medida_jpeg(&JPEG_64_X_32[..9]),
        None,
        "cortado antes do marcador de quadro"
    );
    assert_eq!(
        medida_jpeg(&JPEG_64_X_32[..15]),
        None,
        "cortado no meio da altura e da largura"
    );
}

#[test]
fn imagem_repetida_conta_uma_vez() {
    let png = comum::png_de_madeira();
    let im = contar_imagens(&[png.as_slice(), png.as_slice()]);
    assert_eq!(im.materiais_com_imagem, 2, "dois materiais");
    assert_eq!(im.diferentes, 1, "a mesma imagem conta uma vez");
    assert_eq!(im.bytes, png.len() as u64, "bytes só da imagem diferente");
    assert_eq!(im.png, 1);
    assert_eq!(im.maior_medida, Some((16, 16)));
}

#[test]
fn jpeg_entra_na_contagem() {
    let im = contar_imagens(&[JPEG_64_X_32]);
    assert_eq!(im.jpeg, 1);
    assert_eq!(im.sem_medida, 0);
    assert_eq!(im.maior_medida, Some((64, 32)));
}

#[test]
fn formato_classico_mostra_traco() {
    let inv = analisar(&modelo_do_cenario(), None).expect("o cenário tem de passar");
    assert!(inv.formato_classico);
    let tabela = texto(&inv);
    let linhas_de_peso: Vec<&str> = tabela
        .lines()
        .filter(|l| l.contains("(compactado / descompactado)"))
        .collect();
    assert_eq!(
        linhas_de_peso.len(),
        4,
        "geometria, texturas, miniaturas e resto"
    );
    assert!(
        linhas_de_peso.iter().all(|l| l.ends_with("| - / - |")),
        "sem peso por parte, traço em vez de 0.0 MB"
    );
    assert!(tabela.contains("formato clássico"));
}

#[test]
#[ignore]
fn inventario_de_um_arquivo() {
    let Some(caminho) = std::env::var_os("LEITOR_SKP_UM_ARQUIVO") else {
        escrever_stderr("NÃO RODOU: LEITOR_SKP_UM_ARQUIVO não definida\n");
        return;
    };
    let rotulo = std::env::var("LEITOR_SKP_ROTULO").unwrap_or_else(|_| "real".to_string());
    let bytes = match std::fs::read(Path::new(&caminho)) {
        Ok(bytes) => bytes,
        Err(_) => {
            escrever_stderr(&format!("{rotulo}: não entrou (disco)\n"));
            return;
        }
    };
    match inventario(&bytes) {
        Ok(inv) => escrever_stderr(&texto(&inv)),
        Err(motivo) => escrever_stderr(&format!("{rotulo}: não entrou ({motivo})\n")),
    }
}

#[test]
#[ignore]
fn inventario_dos_reais() {
    let Some(pasta) = std::env::var_os("LEITOR_SKP_REAIS") else {
        escrever_stderr(
            "NÃO RODOU: LEITOR_SKP_REAIS não definida; inventário dos arquivos reais pulado\n",
        );
        return;
    };
    let arquivos = listar_skp(Path::new(&pasta));
    // A variável foi pedida de propósito: pasta sem .skp é erro de configuração, não um teste verde.
    assert!(
        !arquivos.is_empty(),
        "LEITOR_SKP_REAIS aponta para uma pasta sem arquivos .skp: nenhum inventário foi feito."
    );
    let executavel = std::env::current_exe().expect("caminho deste binário de teste");
    let mut relatorio = String::from("# Inventário do peso dos arquivos reais (anônimo)\n\n");
    let mut caidos = Vec::new();
    let mut nao_entraram = Vec::new();
    for (i, caminho) in arquivos.iter().enumerate() {
        let rotulo = format!("real-{}", i + 1);
        let partes = match linhas_do_filho(
            &executavel,
            "inventario_de_um_arquivo",
            &[
                ("LEITOR_SKP_UM_ARQUIVO", caminho.as_os_str()),
                ("LEITOR_SKP_ROTULO", OsStr::new(rotulo.as_str())),
            ],
        ) {
            Some(partes) => partes,
            None => {
                caidos.push(rotulo.clone());
                format!("{rotulo}: o processo caiu (sem memória?)\n")
            }
        };
        if partes.contains("não entrou") {
            nao_entraram.push(rotulo.clone());
        }
        escrever_stderr(&partes);
        relatorio.push_str(&format!("## {rotulo}\n\n{partes}\n"));
        if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
            gravar(Path::new(&destino), &relatorio);
        }
    }
    assert!(
        caidos.is_empty(),
        "o processo filho caiu em: {caidos:?} (os inventários dos outros arquivos estão no relatório)"
    );
    assert!(
        nao_entraram.is_empty(),
        "arquivo que não entrou: {nao_entraram:?} (o motivo de cada um está no relatório)"
    );
}
