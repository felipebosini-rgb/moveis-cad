//! Decodificadores dos três fluxos do `EXT_meshopt_compression`, em Rust puro (sem C), segundo
//! o Apêndice A da especificação:
//!
//! - atributos (modo `ATTRIBUTES`, codec de vértices **versão 0**, cabeçalho `0xa0`);
//! - triângulos (modo `TRIANGLES`, cabeçalho `0xe1`);
//! - sequência de índices (modo `INDICES`, cabeçalho `0xd1`).
//!
//! Só os cabeçalhos da especificação são aceitos. A versão 1 do codec de vértices (`0xa1`)
//! e as versões 0 dos índices (`0xe0`/`0xd0`) existem no `meshoptimizer`, mas não na EXT,
//! então são recusadas com erro claro.
//!
//! Os decodificadores escrevem os bytes em um `Vec<u8>` que o chamador já reservou (sem
//! cópia intermediária). Num erro, o chamador descarta esse `Vec`: o de atributos pode já ter
//! zeros do bloco em curso (até 8 KiB) antes do ponto de erro, e os de triângulos e de
//! sequência param onde o erro aparece. Cada leitura é conferida contra o fim dos dados:
//! nenhum `unsafe`, nenhum pânico.
//!
//! O comportamento sobre entradas inválidas espelha o do `meshoptimizer` (o que ele
//! decodifica, este decodifica igual; o que ele recusa, este recusa). Os testes comparam os
//! dois com o crate `meshopt` (dev-dependency).

/// Cabeçalho do codec de vértices versão 0 (o único aceito sob a EXT).
pub(super) const CABECALHO_ATRIBUTOS: u8 = 0xa0;
/// Cabeçalho do codec de triângulos (versão 1 do codec de índices).
pub(super) const CABECALHO_TRIANGULOS: u8 = 0xe1;
/// Cabeçalho do codec de sequência de índices (versão 1).
pub(super) const CABECALHO_SEQUENCIA: u8 = 0xd1;

/// Bytes da cauda do codec de atributos: a base (um elemento) ocupa ao menos isto.
const CAUDA_MINIMA: usize = 32;
/// Tamanho de um bloco de atributos, em bytes (o limite de `maxBlockElements`).
const BLOCO_BYTES: usize = 8192;
/// Elementos por bloco, no máximo.
const BLOCO_ELEMENTOS_MAX: usize = 256;
/// Tamanho da tabela `codeaux` no fim do fluxo de triângulos.
const TABELA_CODEAUX: usize = 16;
/// Limiar de `fec` a partir do qual o triângulo lê um índice explícito (no codec v1).
const FEC_MAX_RELATIVO: u8 = 13;

const MSG_FALTAM_BYTES: &str = "faltam bytes nos dados comprimidos";

/// Decodifica um fluxo de atributos com `contagem` elementos de `passo` bytes e acrescenta
/// os bytes a `saida`. `passo` é múltiplo de 4 entre 4 e 256 (conferido por quem chama).
pub(super) fn decodificar_atributos(
    comprimidos: &[u8],
    contagem: usize,
    passo: usize,
    saida: &mut Vec<u8>,
) -> Result<(), String> {
    let cabecalho = *comprimidos.first().ok_or(MSG_FALTAM_BYTES)?;
    if cabecalho != CABECALHO_ATRIBUTOS {
        return Err(cabecalho_recusado(cabecalho, CABECALHO_ATRIBUTOS));
    }
    let cauda = passo.max(CAUDA_MINIMA);
    if comprimidos.len() < 1 + cauda {
        return Err("faltam bytes para a cauda (a base dos atributos)".to_string());
    }
    // A base (o primeiro elemento, guardado tal qual) fica nos últimos `passo` bytes.
    let fim_corpo = comprimidos.len() - cauda;
    let mut base = comprimidos[comprimidos.len() - passo..].to_vec();
    let mut leitura = Leitura::novo(&comprimidos[1..fim_corpo]);

    let bloco_max = ((BLOCO_BYTES / passo) & !15).min(BLOCO_ELEMENTOS_MAX);
    let mut canal = vec![0u8; bloco_max.next_multiple_of(16)];
    let mut restantes = contagem;
    while restantes > 0 {
        let vertices = restantes.min(bloco_max);
        let inicio = saida.len();
        saida.resize(inicio + vertices * passo, 0);
        let alinhado = vertices.next_multiple_of(16);
        // Cada canal (byte de posição dentro do elemento) é decodificado sozinho: a sequência
        // de deltas dele só depende do próprio canal.
        for (c, anterior) in base.iter_mut().enumerate() {
            decodificar_canal(&mut leitura, &mut canal[..alinhado])?;
            let mut p = *anterior;
            for (i, delta) in canal[..vertices].iter().enumerate() {
                p = p.wrapping_add(desfazer_zigzag(*delta));
                saida[inicio + i * passo + c] = p;
            }
            *anterior = p;
        }
        restantes -= vertices;
    }
    if leitura.restante() != 0 {
        return Err("sobram bytes nos dados de atributos (o tamanho não confere)".to_string());
    }
    Ok(())
}

/// Decodifica um canal de um bloco: um cabeçalho de 2 bits por grupo de 16 valores e, em
/// seguida, o corpo de cada grupo (ver o Apêndice A, "Mode 0").
fn decodificar_canal(leitura: &mut Leitura<'_>, canal: &mut [u8]) -> Result<(), String> {
    let grupos = canal.len() / 16;
    let cabecalho = leitura.bytes(grupos.div_ceil(4))?;
    for (g, destino) in canal.as_chunks_mut::<16>().0.iter_mut().enumerate() {
        let codigo = (cabecalho[g / 4] >> ((g % 4) * 2)) & 3;
        match codigo {
            0 => destino.fill(0),
            1 => decodificar_grupo_2_bits(leitura, destino)?,
            2 => decodificar_grupo_4_bits(leitura, destino)?,
            _ => destino.copy_from_slice(leitura.bytes(16)?),
        }
    }
    Ok(())
}

/// Grupo de 16 valores com 2 bits cada (4 bytes); o valor `3` é um sentinela e o byte real
/// vem depois dos 4 bytes de códigos, em sequência.
fn decodificar_grupo_2_bits(leitura: &mut Leitura<'_>, destino: &mut [u8]) -> Result<(), String> {
    let codigos = leitura.bytes(4)?;
    for (b, byte) in codigos.iter().enumerate() {
        for n in 0..4 {
            let codigo = (byte >> (6 - 2 * n)) & 3;
            destino[4 * b + n] = if codigo == 3 { leitura.byte()? } else { codigo };
        }
    }
    Ok(())
}

/// Grupo de 16 valores com 4 bits cada (8 bytes); o valor `15` é o sentinela.
fn decodificar_grupo_4_bits(leitura: &mut Leitura<'_>, destino: &mut [u8]) -> Result<(), String> {
    let codigos = leitura.bytes(8)?;
    for (b, byte) in codigos.iter().enumerate() {
        for n in 0..2 {
            let codigo = (byte >> (4 - 4 * n)) & 15;
            destino[2 * b + n] = if codigo == 15 {
                leitura.byte()?
            } else {
                codigo
            };
        }
    }
    Ok(())
}

/// Inverso do zigzag de 8 bits: `(v & 1) ? ~(v >> 1) : (v >> 1)`.
fn desfazer_zigzag(v: u8) -> u8 {
    if v & 1 != 0 { !(v >> 1) } else { v >> 1 }
}

/// Decodifica um fluxo de triângulos (`0xe1`) com `contagem` índices (múltiplo de 3) de
/// `largura` bytes (2 ou 4), acrescentando-os a `saida`.
pub(super) fn decodificar_triangulos(
    comprimidos: &[u8],
    contagem: usize,
    largura: usize,
    saida: &mut Vec<u8>,
) -> Result<(), String> {
    let cabecalho = *comprimidos.first().ok_or(MSG_FALTAM_BYTES)?;
    if cabecalho != CABECALHO_TRIANGULOS {
        return Err(cabecalho_recusado(cabecalho, CABECALHO_TRIANGULOS));
    }
    let codigos_n = contagem / 3;
    if comprimidos.len() < 1 + codigos_n + TABELA_CODEAUX {
        return Err(MSG_FALTAM_BYTES.to_string());
    }
    // Os dados de cada triângulo acabam antes da tabela `codeaux`, que fecha o fluxo.
    let fim_seguro = comprimidos.len() - TABELA_CODEAUX;
    let tabela = &comprimidos[fim_seguro..];
    let codigos = &comprimidos[1..1 + codigos_n];
    let mut pos = 1 + codigos_n;
    let mut est = EstadoTriangulos::novo();

    for &codigo in codigos {
        let (a, b, c) = if codigo < 0xf0 {
            // Aresta recente (X) mais um vértice novo, da fila de vértices ou adjacente ao último.
            let (a, b) = est.aresta(usize::from(codigo >> 4));
            let fec = codigo & 15;
            let c = if fec < FEC_MAX_RELATIVO {
                let do_fifo = est.vertice(usize::from(fec) + 1);
                let novo = fec == 0;
                let c = if novo { est.proximo } else { do_fifo };
                if novo {
                    est.proximo = est.proximo.wrapping_add(1);
                }
                est.empurra_vertice(c, novo);
                c
            } else {
                if pos > fim_seguro {
                    return Err(MSG_FALTAM_BYTES.to_string());
                }
                // Vértice adjacente ao último (-1 ou +1) ou um índice explícito.
                let c = match fec {
                    13 => est.ultimo.wrapping_add_signed(-1),
                    14 => est.ultimo.wrapping_add(1),
                    _ => decodificar_indice(comprimidos, &mut pos, est.ultimo)?,
                };
                est.ultimo = c;
                est.empurra_vertice(c, true);
                c
            };
            est.empurra_aresta(c, b);
            est.empurra_aresta(a, c);
            (a, b, c)
        } else if codigo < 0xfe {
            // Três índices pela tabela `codeaux`, que diz de onde vem cada um.
            let codeaux = tabela[usize::from(codigo & 15)];
            let feb = usize::from(codeaux >> 4);
            let fec = usize::from(codeaux & 15);
            let a = est.proximo;
            est.proximo = est.proximo.wrapping_add(1);
            let feb_zero = feb == 0;
            let b_fifo = est.vertice(feb);
            let b = if feb_zero { est.proximo } else { b_fifo };
            if feb_zero {
                est.proximo = est.proximo.wrapping_add(1);
            }
            let fec_zero = fec == 0;
            let c_fifo = est.vertice(fec);
            let c = if fec_zero { est.proximo } else { c_fifo };
            if fec_zero {
                est.proximo = est.proximo.wrapping_add(1);
            }
            est.empurra_vertice(a, true);
            est.empurra_vertice(b, feb_zero);
            est.empurra_vertice(c, fec_zero);
            est.empurra_aresta(b, a);
            est.empurra_aresta(c, b);
            est.empurra_aresta(a, c);
            (a, b, c)
        } else {
            // Código explícito: `0xfe` (a é novo) ou `0xff` (a é lido), e um byte `codeaux`.
            if pos > fim_seguro {
                return Err(MSG_FALTAM_BYTES.to_string());
            }
            let codeaux = *comprimidos.get(pos).ok_or(MSG_FALTAM_BYTES)?;
            pos += 1;
            let a_novo = codigo == 0xfe;
            let feb = usize::from(codeaux >> 4);
            let fec = usize::from(codeaux & 15);
            if codeaux == 0 {
                // Reinício da sequência de índices novos (concatenação de fluxos).
                est.proximo = 0;
            }
            let mut a = 0;
            if a_novo {
                a = est.proximo;
                est.proximo = est.proximo.wrapping_add(1);
            }
            let mut b = if feb == 0 {
                let v = est.proximo;
                est.proximo = est.proximo.wrapping_add(1);
                v
            } else {
                est.vertice(feb)
            };
            let mut c = if fec == 0 {
                let v = est.proximo;
                est.proximo = est.proximo.wrapping_add(1);
                v
            } else {
                est.vertice(fec)
            };
            if !a_novo {
                a = decodificar_indice(comprimidos, &mut pos, est.ultimo)?;
                est.ultimo = a;
            }
            if feb == 15 {
                b = decodificar_indice(comprimidos, &mut pos, est.ultimo)?;
                est.ultimo = b;
            }
            if fec == 15 {
                c = decodificar_indice(comprimidos, &mut pos, est.ultimo)?;
                est.ultimo = c;
            }
            est.empurra_vertice(a, true);
            est.empurra_vertice(b, feb == 0 || feb == 15);
            est.empurra_vertice(c, fec == 0 || fec == 15);
            est.empurra_aresta(b, a);
            est.empurra_aresta(c, b);
            est.empurra_aresta(a, c);
            (a, b, c)
        };
        escrever_triangulo(saida, largura, a, b, c);
    }

    if pos != fim_seguro {
        return Err(
            "os dados de triângulos não batem com o tamanho (sobram ou faltam bytes)".to_string(),
        );
    }
    Ok(())
}

/// Estado do decodificador de triângulos: o próximo índice novo, o último índice explícito,
/// a fila de arestas (16) e a de vértices (16). As filas começam com `0xffffffff`, como no
/// `meshoptimizer`.
struct EstadoTriangulos {
    proximo: u32,
    ultimo: u32,
    arestas: [[u32; 2]; 16],
    arestas_pos: usize,
    vertices: [u32; 16],
    vertices_pos: usize,
}

impl EstadoTriangulos {
    fn novo() -> Self {
        Self {
            proximo: 0,
            ultimo: 0,
            arestas: [[u32::MAX; 2]; 16],
            arestas_pos: 0,
            vertices: [u32::MAX; 16],
            vertices_pos: 0,
        }
    }

    /// Aresta `k` posições atrás (0 é a mais recente).
    fn aresta(&self, k: usize) -> (u32, u32) {
        let [a, b] = self.arestas[(self.arestas_pos + 15 - k) & 15];
        (a, b)
    }

    fn empurra_aresta(&mut self, a: u32, b: u32) {
        self.arestas[self.arestas_pos] = [a, b];
        self.arestas_pos = (self.arestas_pos + 1) & 15;
    }

    /// Vértice `k` posições atrás (0 é o mais recente). Com `k` de 1 a 15.
    fn vertice(&self, k: usize) -> u32 {
        self.vertices[(self.vertices_pos + 16 - k) & 15]
    }

    /// Empurra um vértice só quando `empurra` é verdadeiro. Sem empurrar, o `meshoptimizer`
    /// escreve no slot da posição atual sem avançá-la; esse slot só volta a ser lido depois
    /// de um empurrão real, que o sobrescreve, então não escrever é equivalente.
    fn empurra_vertice(&mut self, v: u32, empurra: bool) {
        if empurra {
            self.vertices[self.vertices_pos] = v;
            self.vertices_pos = (self.vertices_pos + 1) & 15;
        }
    }
}

fn escrever_triangulo(saida: &mut Vec<u8>, largura: usize, a: u32, b: u32, c: u32) {
    for v in [a, b, c] {
        escrever_indice(saida, largura, v);
    }
}

/// Acrescenta um índice com `largura` bytes (2 ou 4), little-endian. Com 2 bytes o valor é
/// truncado, como no `meshoptimizer`.
fn escrever_indice(saida: &mut Vec<u8>, largura: usize, v: u32) {
    if largura == 2 {
        saida.extend_from_slice(&(v as u16).to_le_bytes());
    } else {
        saida.extend_from_slice(&v.to_le_bytes());
    }
}

/// Decodifica uma sequência de índices (`0xd1`) com `contagem` índices, acrescentando-os a
/// `saida` com `largura` bytes cada (2 ou 4).
pub(super) fn decodificar_sequencia(
    comprimidos: &[u8],
    contagem: usize,
    largura: usize,
    saida: &mut Vec<u8>,
) -> Result<(), String> {
    let cabecalho = *comprimidos.first().ok_or(MSG_FALTAM_BYTES)?;
    if cabecalho != CABECALHO_SEQUENCIA {
        return Err(cabecalho_recusado(cabecalho, CABECALHO_SEQUENCIA));
    }
    if comprimidos.len() < 1 + contagem + 4 {
        return Err(MSG_FALTAM_BYTES.to_string());
    }
    // Os quatro últimos bytes são reservados (zero) e ficam fora dos dados.
    let fim_seguro = comprimidos.len() - 4;
    let mut pos = 1;
    let mut ultimo = [0u32; 2];
    for _ in 0..contagem {
        if pos >= fim_seguro {
            return Err(MSG_FALTAM_BYTES.to_string());
        }
        let v = ler_varint(comprimidos, &mut pos)?;
        let base = (v & 1) as usize;
        let v = v >> 1;
        let delta = (v >> 1) ^ 0u32.wrapping_sub(v & 1);
        let indice = ultimo[base].wrapping_add(delta);
        ultimo[base] = indice;
        escrever_indice(saida, largura, indice);
    }
    if pos != fim_seguro {
        return Err(
            "a sequência de índices não bate com o tamanho (sobram ou faltam bytes)".to_string(),
        );
    }
    Ok(())
}

/// Índice codificado como delta em relação a `ultimo` (o `decodeIndex` do Apêndice A).
fn decodificar_indice(dados: &[u8], pos: &mut usize, ultimo: u32) -> Result<u32, String> {
    let v = ler_varint(dados, pos)?;
    let delta = (v >> 1) ^ 0u32.wrapping_sub(v & 1);
    Ok(ultimo.wrapping_add(delta))
}

/// Varint de 7 bits (LEB128 sem sinal), no máximo 5 bytes: como no `meshoptimizer`, depois
/// do quinto byte o valor para (um bit de continuação ali é ignorado).
fn ler_varint(dados: &[u8], pos: &mut usize) -> Result<u32, String> {
    let primeiro = le_byte(dados, pos)?;
    if primeiro < 128 {
        return Ok(u32::from(primeiro));
    }
    let mut resultado = u32::from(primeiro & 127);
    let mut deslocamento = 7;
    for _ in 0..4 {
        let grupo = le_byte(dados, pos)?;
        resultado |= u32::from(grupo & 127) << deslocamento;
        deslocamento += 7;
        if grupo < 128 {
            break;
        }
    }
    Ok(resultado)
}

fn le_byte(dados: &[u8], pos: &mut usize) -> Result<u8, String> {
    let byte = *dados.get(*pos).ok_or(MSG_FALTAM_BYTES)?;
    *pos += 1;
    Ok(byte)
}

fn cabecalho_recusado(lido: u8, esperado: u8) -> String {
    format!(
        "o cabeçalho {lido:#04x} não é o da especificação ({esperado:#04x}); \
         versões diferentes não são aceitas sob EXT_meshopt_compression"
    )
}

/// Leitura sequencial com conferência de fim.
struct Leitura<'a> {
    dados: &'a [u8],
    pos: usize,
}

impl<'a> Leitura<'a> {
    fn novo(dados: &'a [u8]) -> Self {
        Self { dados, pos: 0 }
    }

    fn restante(&self) -> usize {
        self.dados.len() - self.pos
    }

    fn byte(&mut self) -> Result<u8, String> {
        le_byte(self.dados, &mut self.pos)
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let fim = self.pos.checked_add(n).ok_or(MSG_FALTAM_BYTES)?;
        let fatia = self.dados.get(self.pos..fim).ok_or(MSG_FALTAM_BYTES)?;
        self.pos = fim;
        Ok(fatia)
    }
}
