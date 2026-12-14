//! Gerador do recurso de ícone do Windows (`.res`) a partir de um `.ico`.
//!
//! Compartilhado pelos dois `build.rs` (`crates/app/build.rs` e `crates/instalador/build.rs`), que o
//! incluem com `#[path]`, e pelos testes do `app`. Não usa dependências: escreve o formato binário
//! de recursos do Windows, com um `RT_ICON` (tipo 3) por imagem do `.ico` (ids 1..N, dados iguais
//! aos do arquivo) e um `RT_GROUP_ICON` (tipo 14) com id 1, que o Windows usa como ícone 0 do `.exe`.
//!
//! Idioma dos recursos: 0x0409 (inglês dos EUA), o idioma padrão do `rc.exe` e do `windres`. Um
//! ícone só existe em um idioma, e o Windows acha esse idioma como fallback em qualquer região.

/// Tipo do recurso de uma imagem do ícone (RT_ICON).
const RT_ICON: u16 = 3;
/// Tipo do recurso que descreve o grupo de imagens (RT_GROUP_ICON).
const RT_GROUP_ICON: u16 = 14;
/// Id do grupo: o ícone 0 do executável.
const ID_GRUPO: u16 = 1;
/// Flags de memória (MEMORYFLAGS) de cada tipo, como o `rc.exe` grava.
const FLAGS_ICONE: u16 = 0x1010;
const FLAGS_GRUPO: u16 = 0x1030;
/// Idioma dos recursos: 0x0409 (inglês dos EUA).
const IDIOMA: u16 = 0x0409;
/// Tamanho do cabeçalho de cada entrada do `.res`.
const CABECALHO_ENTRADA: u32 = 32;

/// Uma imagem do `.ico`: a entrada do diretório e os bytes da imagem.
struct Imagem<'a> {
    largura: u8,
    altura: u8,
    cores: u8,
    planos: u16,
    bits: u16,
    dados: &'a [u8],
}

/// Converte o conteúdo de um `.ico` no recurso `.res` que o `link.exe` e o `windres` aceitam.
///
/// Erra (com mensagem em português) se o `.ico` estiver truncado, não for do tipo ícone ou tiver
/// alguma imagem apontando para fora do arquivo.
pub fn res_do_ico(ico: &[u8]) -> Result<Vec<u8>, String> {
    let imagens = ler_imagens(ico)?;
    let mut res = Vec::new();
    // A primeira entrada do `.res` é sempre vazia (tipo 0, nome 0), como o `rc.exe` grava.
    entrada(&mut res, 0, 0, 0, 0, &[]);
    for (i, imagem) in imagens.iter().enumerate() {
        entrada(
            &mut res,
            RT_ICON,
            (i + 1) as u16,
            FLAGS_ICONE,
            IDIOMA,
            imagem.dados,
        );
    }
    entrada(
        &mut res,
        RT_GROUP_ICON,
        ID_GRUPO,
        FLAGS_GRUPO,
        IDIOMA,
        &grupo(&imagens),
    );
    Ok(res)
}

/// Lê o diretório do `.ico` e devolve cada imagem, validando os limites do arquivo.
fn ler_imagens(ico: &[u8]) -> Result<Vec<Imagem<'_>>, String> {
    if ico.len() < 6 {
        return Err(format!(
            "arquivo de {} bytes: menor que o cabeçalho do .ico (6 bytes)",
            ico.len()
        ));
    }
    let tipo = u16_em(ico, 2);
    if tipo != 1 {
        return Err(format!(
            "tipo {tipo} no cabeçalho do .ico (esperado 1, ícone)"
        ));
    }
    let quantidade = u16_em(ico, 4) as usize;
    if quantidade == 0 {
        return Err("o .ico não tem nenhuma imagem".into());
    }
    let fim_do_diretorio = 6 + 16 * quantidade;
    if ico.len() < fim_do_diretorio {
        return Err(format!(
            "o diretório de {quantidade} imagens não cabe no arquivo de {} bytes (truncado?)",
            ico.len()
        ));
    }
    let mut imagens = Vec::with_capacity(quantidade);
    for i in 0..quantidade {
        let p = 6 + 16 * i;
        let tamanho = u32_em(ico, p + 8) as usize;
        let deslocamento = u32_em(ico, p + 12) as usize;
        let fim = deslocamento.checked_add(tamanho);
        let dentro = match fim {
            Some(fim) => tamanho > 0 && fim <= ico.len(),
            None => false,
        };
        if !dentro {
            return Err(format!(
                "a imagem {} aponta para fora do arquivo (deslocamento {deslocamento}, tamanho {tamanho}, arquivo de {} bytes)",
                i + 1,
                ico.len()
            ));
        }
        // Em PNG e em algumas entradas o `.ico` grava planos e bits zerados: o grupo usa 1 e 32.
        let planos = match u16_em(ico, p + 4) {
            0 => 1,
            outro => outro,
        };
        let bits = match u16_em(ico, p + 6) {
            0 => 32,
            outro => outro,
        };
        imagens.push(Imagem {
            largura: ico[p],
            altura: ico[p + 1],
            cores: ico[p + 2],
            planos,
            bits,
            dados: &ico[deslocamento..deslocamento + tamanho],
        });
    }
    Ok(imagens)
}

/// O `GRPICONDIR` do grupo: cabeçalho e uma `GRPICONDIRENTRY` de 14 bytes por imagem.
fn grupo(imagens: &[Imagem<'_>]) -> Vec<u8> {
    let mut g = Vec::with_capacity(6 + 14 * imagens.len());
    g.extend_from_slice(&0u16.to_le_bytes());
    g.extend_from_slice(&1u16.to_le_bytes());
    g.extend_from_slice(&(imagens.len() as u16).to_le_bytes());
    for (i, imagem) in imagens.iter().enumerate() {
        g.push(imagem.largura);
        g.push(imagem.altura);
        g.push(imagem.cores);
        g.push(0);
        g.extend_from_slice(&imagem.planos.to_le_bytes());
        g.extend_from_slice(&imagem.bits.to_le_bytes());
        g.extend_from_slice(&(imagem.dados.len() as u32).to_le_bytes());
        g.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }
    g
}

/// Grava uma entrada do `.res`: cabeçalho de 32 bytes, os dados e zeros até múltiplo de 4.
fn entrada(saida: &mut Vec<u8>, tipo: u16, nome: u16, flags: u16, idioma: u16, dados: &[u8]) {
    saida.extend_from_slice(&(dados.len() as u32).to_le_bytes());
    saida.extend_from_slice(&CABECALHO_ENTRADA.to_le_bytes());
    // TYPE e NAME: 0xFFFF seguido do valor, que é a forma numérica do recurso.
    saida.extend_from_slice(&0xFFFFu16.to_le_bytes());
    saida.extend_from_slice(&tipo.to_le_bytes());
    saida.extend_from_slice(&0xFFFFu16.to_le_bytes());
    saida.extend_from_slice(&nome.to_le_bytes());
    saida.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    saida.extend_from_slice(&flags.to_le_bytes());
    saida.extend_from_slice(&idioma.to_le_bytes());
    saida.extend_from_slice(&0u32.to_le_bytes()); // Version
    saida.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    saida.extend_from_slice(dados);
    let folga = (4 - saida.len() % 4) % 4;
    saida.resize(saida.len() + folga, 0);
}

/// Lê um u16 little-endian. O chamador confere os limites antes.
fn u16_em(bytes: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([bytes[p], bytes[p + 1]])
}

/// Lê um u32 little-endian. O chamador confere os limites antes.
fn u32_em(bytes: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]])
}
