//! Tira do .skp as definições (7C15) e as imagens de
//! material e devolve um arquivo que a OpenSKP lê sem elas.

use std::collections::HashSet;

use openskp::ParseOptions;
use openskp::face_groups::sniff_image_mime;
use openskp::internal::bytes::{TlvHeader, tag_at, tlv_headers_slice, wrapped_model_records};
use openskp::internal::{Tag, is_legacy, valid_header};
use openskp::observability::{ParseStage, emit_progress};
use openskp::zip::{ZipArchive, ZipFileStat, write_zip};

use super::Reserva;

/// Sufixo fixo da marca de imagem, depois da assinatura do formato.
const MARCA: &[u8] = b"AXMARCA";

/// Texto que um material cita quando aponta para uma miniatura.
const MINIATURA: &[u8] = b"thumbnails/";

/// O arquivo enxuto. `bytes` é o .skp sem a geometria das definições e sem as imagens de material; o
/// modelo que ele carrega (o `model.dat` enxuto) só existe ali dentro. `modelo` é o `model.dat` original,
/// descomprimido e inteiro. `definicoes` são os cabeçalhos dos componentes (7C15) e seus offsets apontam
/// para `modelo`. `imagens` são as imagens distintas, com a entrada do ZIP de onde vieram.
#[derive(Debug)]
pub(super) struct Enxuto {
    pub bytes: Vec<u8>,
    pub modelo: Vec<u8>,
    pub definicoes: Vec<TlvHeader>,
    pub imagens: Vec<Imagem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Imagem {
    pub entrada: u32,
    pub marca: Vec<u8>,
}

/// Uma imagem já vista, para comparar a próxima de mesmo crc e mesmo tamanho.
struct Vista {
    crc: u32,
    tamanho: u64,
    entrada: u32,
    numero: usize,
}

pub(super) fn enxugar(dados: &[u8], o: &ParseOptions) -> Result<Enxuto, Reserva> {
    if is_legacy(dados) || !valid_header(dados) {
        return Err(Reserva("formato clássico"));
    }
    let inicio = inicio_do_zip(dados).ok_or(Reserva("sem início de ZIP"))?;
    let zip = ZipArchive::new(&dados[inicio..]).map_err(|_| Reserva("ZIP ilegível"))?;
    let entradas: Vec<ZipFileStat> = (0..zip.len() as u32)
        .map(|i| zip.stat(i).map_err(|_| Reserva("entrada ilegível")))
        .collect::<Result<_, _>>()?;
    for st in &entradas {
        if std::str::from_utf8(&st.filename).is_err() {
            return Err(Reserva("nome de entrada fora do UTF-8"));
        }
    }
    conferir_entradas(&entradas)?;

    let indice_modelo = zip.locate(b"model.dat").ok_or(Reserva("sem model.dat"))?;
    let modelo = zip
        .extract(indice_modelo)
        .map_err(|_| Reserva("model.dat ilegível"))?;
    let (modelo_enxuto, definicoes) = enxugar_modelo(&modelo)?;
    let mut modelo_enxuto = Some(modelo_enxuto);

    // As miniaturas só são puladas se nenhum `materials/*.xml` as cita. Se alguma cita, a leitura em peças não
    // sabe o que o material pede, e a reserva.
    for st in &entradas {
        let nome = String::from_utf8_lossy(&st.filename);
        if st.is_directory || !nome.starts_with("materials/") || !nome.ends_with(".xml") {
            continue;
        }
        emit_progress(o, ParseStage::TlvWalk, 0, 1);
        let xml = zip
            .extract(st.index)
            .map_err(|_| Reserva("entrada ilegível"))?;
        if xml.windows(MINIATURA.len()).any(|w| w == MINIATURA) {
            return Err(Reserva("material aponta para miniatura"));
        }
    }

    let mut saida: Vec<(String, Vec<u8>)> = Vec::with_capacity(entradas.len());
    let mut guardadas = Guardadas::default();
    for st in &entradas {
        emit_progress(o, ParseStage::TlvWalk, 0, 1);
        let nome = String::from_utf8_lossy(&st.filename).into_owned();
        if st.is_directory
            || nome.starts_with("thumbnails/")
            || nome.starts_with("scene_thumbnails/")
        {
            continue;
        }
        if st.index == indice_modelo {
            // O modelo enxuto vai para o ZIP sem cópia; `take` garante que ele sai uma vez só.
            let enxuto = modelo_enxuto.take().ok_or(Reserva("model.dat repetido"))?;
            saida.push((nome, enxuto));
            continue;
        }
        let conteudo = zip
            .extract(st.index)
            .map_err(|_| Reserva("entrada ilegível"))?;
        let imagem_de_material = nome
            .starts_with("materials/")
            .then(|| sniff_image_mime(&conteudo))
            .flatten();
        if let Some(formato) = imagem_de_material {
            let marca = marca_da_imagem(&zip, st, &conteudo, formato, o, &mut guardadas)?;
            saida.push((nome, marca));
            continue;
        }
        saida.push((nome, conteudo));
    }

    let refs: Vec<(&str, &[u8])> = saida
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let mut bytes = dados[..inicio].to_vec();
    bytes.extend_from_slice(&write_zip(&refs));
    Ok(Enxuto {
        bytes,
        modelo,
        definicoes,
        imagens: guardadas.imagens,
    })
}

/// Modelo enxuto grande demais: mais de 64 MiB e mais de um quarto do original. A raiz ficaria três vezes na
/// memória, então a reserva.
fn conferir_tamanho_do_enxuto(enxuto: u64, original: u64) -> Result<(), Reserva> {
    const LIMITE: u64 = 64 * 1024 * 1024;
    if enxuto > LIMITE && enxuto.saturating_mul(4) > original {
        return Err(Reserva("quase tudo fora de grupos"));
    }
    Ok(())
}

/// O ZIP que a leitura em peças não aceita: mais de 65535 entradas, nome fora do padrão (vazio, com byte 0 ou
/// com mais de 511 bytes), nome de entrada repetido sem diferença de maiúsculas e minúsculas, ou entrada de
/// 1 MiB ou mais com razão de compressão suspeita (a mesma regra de `validate_entry_size` da OpenSKP). Quem dá
/// o erro é o caminho de hoje.
fn conferir_entradas(entradas: &[ZipFileStat]) -> Result<(), Reserva> {
    if entradas.len() > 65535 {
        return Err(Reserva("ZIP com entradas demais"));
    }
    let mut nomes = HashSet::new();
    for st in entradas {
        if st.filename.is_empty() || st.filename.contains(&0) || st.filename.len() > 511 {
            return Err(Reserva("nome de entrada fora do padrão"));
        }
        if !nomes.insert(st.filename.to_ascii_lowercase()) {
            return Err(Reserva("nome de entrada repetido"));
        }
        if razao_suspeita(st.uncomp_size, st.comp_size) {
            return Err(Reserva("razão de compressão suspeita"));
        }
    }
    Ok(())
}

/// Entrada declarada com 1 MiB ou mais que está comprimida em 0 bytes, ou com mais de 1000 vezes o
/// comprimido. Tamanho declarado 0 e abaixo de 1 MiB passam.
fn razao_suspeita(declarado: u64, comprimido: u64) -> bool {
    const UM_MIB: u64 = 1024 * 1024;
    declarado >= UM_MIB && (comprimido == 0 || declarado > comprimido.saturating_mul(1000))
}

/// Início do ZIP: o primeiro `PK\x03\x04` nos primeiros 4096 bytes.
fn inicio_do_zip(d: &[u8]) -> Option<usize> {
    (0..4096).find(|&i| d.get(i..i + 4) == Some(b"PK\x03\x04".as_slice()))
}

/// Imagens de material já vistas: as distintas, na ordem, e as conferências para a próxima de mesmo crc e
/// tamanho. `conferencias_erradas` conta só as leituras do ZIP cujo conteúdo deu diferente da imagem que se
/// conferia (mesmo crc e tamanho, outro conteúdo). A mesma imagem em muitos materiais não conta.
#[derive(Default)]
struct Guardadas {
    imagens: Vec<Imagem>,
    vistas: Vec<Vista>,
    conferencias_erradas: usize,
}

/// Conferências erradas do ZIP, no arquivo inteiro. Passou disso, a reserva.
const CONFERENCIAS_ERRADAS_MAXIMAS: usize = 64;

/// Marca da imagem: assinatura do formato (3 bytes do JPEG, 8 do PNG), `AXMARCA` e o número da imagem em
/// u32 little-endian. Imagem de conteúdo igual a uma já vista leva a mesma marca.
fn marca_da_imagem(
    zip: &ZipArchive<'_>,
    st: &ZipFileStat,
    conteudo: &[u8],
    formato: &str,
    o: &ParseOptions,
    guardadas: &mut Guardadas,
) -> Result<Vec<u8>, Reserva> {
    let Guardadas {
        imagens,
        vistas,
        conferencias_erradas,
    } = guardadas;
    for vista in vistas.iter() {
        if vista.crc == st.crc32 && vista.tamanho == st.uncomp_size {
            // Consulta de cancelamento antes de cada leitura de conferência.
            emit_progress(o, ParseStage::TlvWalk, 0, 1);
            let outra = zip
                .extract(vista.entrada)
                .map_err(|_| Reserva("entrada ilegível"))?;
            if outra == conteudo {
                return Ok(imagens[vista.numero].marca.clone());
            }
            *conferencias_erradas += 1;
            if *conferencias_erradas > CONFERENCIAS_ERRADAS_MAXIMAS {
                return Err(Reserva("imagens demais com a mesma conferência"));
            }
        }
    }
    let numero = imagens.len();
    let assinatura = if formato == "image/jpeg" {
        &conteudo[..3]
    } else {
        &conteudo[..8]
    };
    let mut marca = assinatura.to_vec();
    marca.extend_from_slice(MARCA);
    marca.extend_from_slice(&(numero as u32).to_le_bytes());
    vistas.push(Vista {
        crc: st.crc32,
        tamanho: st.uncomp_size,
        entrada: st.index,
        numero,
    });
    imagens.push(Imagem {
        entrada: st.index,
        marca: marca.clone(),
    });
    Ok(marca)
}

/// Tira as definições do modelo. Devolve o modelo enxuto (com o embrulho `F4 01` se o original tinha) e os
/// cabeçalhos dos componentes.
fn enxugar_modelo(modelo: &[u8]) -> Result<(Vec<u8>, Vec<TlvHeader>), Reserva> {
    let grande = wrapped_model_records(
        modelo.len() as u64,
        |p| u16::from_le_bytes([modelo[p as usize], modelo[p as usize + 1]]),
        |p| le_u32(modelo, p as usize + 2),
    );
    if grande.is_some() {
        return Err(Reserva("modelo grande embrulhado"));
    }
    let mut registros = filhos(modelo, 0, modelo.len())?;
    let embrulhado = registros.len() == 1 && etiqueta(modelo, registros[0].offset)? == "F401";
    if embrulhado {
        let h = registros[0];
        let inicio = h.offset as usize + 6;
        registros = filhos(modelo, inicio, inicio + h.size as usize)?;
    }

    // Primeiro decide o que sai (as definições) e o que fica; o tamanho do que fica é conferido antes de
    // copiar nada.
    let mut definicoes = Vec::new();
    let mut ficam = Vec::new();
    for h in registros {
        if etiqueta(modelo, h.offset)? == "F901" {
            let componentes = componentes_do_registro(modelo, h)?;
            if !componentes.is_empty() {
                definicoes.extend(componentes);
                continue;
            }
        }
        ficam.push(h);
    }
    // Sem embrulho, um único registro F401 que sobra seria lido pela OpenSKP como embrulho.
    if !embrulhado && ficam.len() == 1 && etiqueta(modelo, ficam[0].offset)? == "F401" {
        return Err(Reserva("registro único depois de enxugar"));
    }
    let tamanho_que_fica: u64 = ficam.iter().map(|h| 6 + h.size).sum();
    conferir_tamanho_do_enxuto(tamanho_que_fica, modelo.len() as u64)?;
    let mut corpo = Vec::with_capacity(tamanho_que_fica as usize);
    for h in ficam {
        let inicio = h.offset as usize;
        let fim = inicio + 6 + h.size as usize;
        let bytes = modelo
            .get(inicio..fim)
            .ok_or(Reserva("registro fora do modelo"))?;
        corpo.extend_from_slice(bytes);
    }

    if !embrulhado {
        return Ok((corpo, definicoes));
    }
    let tamanho =
        u32::try_from(corpo.len()).map_err(|_| Reserva("modelo grande demais para o embrulho"))?;
    let mut saida = vec![0xF4u8, 0x01];
    saida.extend_from_slice(&tamanho.to_le_bytes());
    saida.extend_from_slice(&corpo);
    Ok((saida, definicoes))
}

/// Os componentes (7C15) de um registro F901, pelo caminho 7017 > 7117, como a OpenSKP faz. Vazio se o
/// caminho não existe.
fn componentes_do_registro(modelo: &[u8], registro: TlvHeader) -> Result<Vec<TlvHeader>, Reserva> {
    let mut nivel = filhos_do_registro(modelo, registro)?;
    for esperado in ["7017", "7117"] {
        let Some(proximo) = achar(modelo, &nivel, esperado)? else {
            return Ok(Vec::new());
        };
        nivel = filhos_do_registro(modelo, proximo)?;
    }
    let mut componentes = Vec::new();
    for h in nivel {
        if etiqueta(modelo, h.offset)? == "7C15" {
            componentes.push(h);
        }
    }
    Ok(componentes)
}

fn achar(
    modelo: &[u8],
    registros: &[TlvHeader],
    esperada: &str,
) -> Result<Option<TlvHeader>, Reserva> {
    for &h in registros {
        if etiqueta(modelo, h.offset)? == esperada {
            return Ok(Some(h));
        }
    }
    Ok(None)
}

fn filhos(modelo: &[u8], inicio: usize, fim: usize) -> Result<Vec<TlvHeader>, Reserva> {
    tlv_headers_slice(modelo, inicio, fim).map_err(|_| Reserva("registros ilegíveis"))
}

fn filhos_do_registro(modelo: &[u8], h: TlvHeader) -> Result<Vec<TlvHeader>, Reserva> {
    let inicio = h.offset as usize + 6;
    filhos(modelo, inicio, inicio + h.size as usize)
}

fn etiqueta(modelo: &[u8], offset: u64) -> Result<Tag, Reserva> {
    tag_at(modelo, offset as usize).map_err(|_| Reserva("registro ilegível"))
}

fn le_u32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

#[cfg(test)]
mod testes {
    use super::super::ajudas::{gerar_vff, png_de_cor};
    use super::*;
    use openskp::ParseOptions;
    use openskp::create::FaceOptions;
    use openskp::internal::{RawDefinition, full_parse};

    #[test]
    fn enxuto_nao_perde_nada() {
        let azul = png_de_cor([10, 20, 200]);
        let verde = png_de_cor([20, 200, 10]);
        let original = gerar_vff(5, 50, &[azul.clone(), azul, verde]);
        let enxuto = enxugar(&original, &ParseOptions::default())
            .expect("o arquivo de teste deve passar pelo enxugamento");
        assert_eq!(enxuto.definicoes.len(), 5);
        assert_eq!(enxuto.imagens.len(), 2);

        let o = ParseOptions::default();
        let antes = full_parse(&original, &o).expect("ler o original");
        let depois = full_parse(&enxuto.bytes, &o).expect("ler o enxuto");
        assert!(depois.definitions.is_empty());
        assert_eq!(depois.layer_colors, antes.layer_colors);
        assert_eq!(depois.layer_order, antes.layer_order);
        assert_eq!(depois.layer_id_to_name, antes.layer_id_to_name);
        assert_eq!(depois.layer_hidden, antes.layer_hidden);
        assert_eq!(depois.material_id_to_name, antes.material_id_to_name);
        assert_eq!(depois.face_colors, antes.face_colors);
        assert_eq!(
            depois.materials.keys().collect::<Vec<_>>(),
            antes.materials.keys().collect::<Vec<_>>()
        );
        assert_eq!(depois.styles, antes.styles);
        // O `offset` de cada instância é a posição do registro no arquivo, que muda com o enxugamento.
        // Só ele sai da comparação; o resto da raiz é comparado inteiro.
        assert_eq!(sem_offset(depois.root), sem_offset(antes.root));
    }

    /// A raiz com o `offset` de todas as instâncias zerado (ver o teste `enxuto_nao_perde_nada`).
    fn sem_offset(mut raiz: RawDefinition) -> RawDefinition {
        for i in raiz.builder.instances.iter_mut() {
            i.offset = 0;
        }
        raiz
    }

    #[test]
    fn modelo_que_sobra_grande_demais_pede_reserva() {
        const MIB: u64 = 1024 * 1024;
        assert!(conferir_tamanho_do_enxuto(10 * MIB, 20 * MIB).is_ok());
        assert!(conferir_tamanho_do_enxuto(65 * MIB, 1000 * MIB).is_ok());
        assert!(matches!(
            conferir_tamanho_do_enxuto(65 * MIB, 100 * MIB),
            Err(Reserva("quase tudo fora de grupos"))
        ));
    }

    #[test]
    fn zip_com_nome_repetido_ou_razao_suspeita_pede_reserva() {
        let repetido = write_zip(&[("a.txt", b"x".as_slice()), ("a.txt", b"y".as_slice())]);
        let zip = ZipArchive::new(&repetido).expect("zip de teste");
        let entradas: Vec<ZipFileStat> = (0..zip.len() as u32)
            .map(|i| zip.stat(i).expect("entrada"))
            .collect();
        assert!(matches!(
            conferir_entradas(&entradas),
            Err(Reserva("nome de entrada repetido"))
        ));

        let zeros = vec![0u8; 4 * 1024 * 1024];
        let grande = write_zip(&[("grande.bin", zeros.as_slice())]);
        let zip = ZipArchive::new(&grande).expect("zip de teste");
        let entradas: Vec<ZipFileStat> = (0..zip.len() as u32)
            .map(|i| zip.stat(i).expect("entrada"))
            .collect();
        assert!(matches!(
            conferir_entradas(&entradas),
            Err(Reserva("razão de compressão suspeita"))
        ));

        let pequeno = write_zip(&[("pequeno.bin", b"abc".as_slice())]);
        let zip = ZipArchive::new(&pequeno).expect("zip de teste");
        let entradas: Vec<ZipFileStat> = (0..zip.len() as u32)
            .map(|i| zip.stat(i).expect("entrada"))
            .collect();
        assert!(conferir_entradas(&entradas).is_ok());
    }

    #[test]
    fn razao_de_compressao_segue_a_regra() {
        const MIB: u64 = 1024 * 1024;
        assert!(!razao_suspeita(0, 0));
        assert!(!razao_suspeita(MIB - 1, 0));
        assert!(razao_suspeita(MIB, 0));
        assert!(!razao_suspeita(1000 * 4096, 4096));
        assert!(razao_suspeita(1000 * 4096 + 1, 4096));
    }

    /// Estatísticas das entradas de um ZIP de teste, como `enxugar` as lê.
    fn estatisticas(zip_bytes: &[u8]) -> Vec<ZipFileStat> {
        let zip = ZipArchive::new(zip_bytes).expect("zip de teste");
        (0..zip.len() as u32)
            .map(|i| zip.stat(i).expect("entrada"))
            .collect()
    }

    /// Estatística só com o nome. Serve para nome que o ZIP real não entrega: a leitura corta o nome em 511
    /// bytes e no primeiro byte 0, então o teste monta a estatística à mão.
    fn com_nome(nome: Vec<u8>) -> ZipFileStat {
        ZipFileStat {
            index: 0,
            filename: nome,
            comp_size: 0,
            uncomp_size: 0,
            crc32: 0,
            method: 0,
            bit_flag: 0,
            local_header_ofs: 0,
            external_attr: 0,
            is_directory: false,
        }
    }

    #[test]
    fn nome_de_entrada_fora_do_padrao_pede_reserva() {
        for nome in [Vec::new(), b"a\0b".to_vec(), vec![b'a'; 512]] {
            assert!(matches!(
                conferir_entradas(&[com_nome(nome)]),
                Err(Reserva("nome de entrada fora do padrão"))
            ));
        }
        assert!(conferir_entradas(&[com_nome(vec![b'a'; 511])]).is_ok());
    }

    #[test]
    fn nome_repetido_nao_diferencia_maiusculas_e_511_passa() {
        let zip_bytes = write_zip(&[("a.TXT", b"x".as_slice()), ("A.txt", b"y".as_slice())]);
        assert!(matches!(
            conferir_entradas(&estatisticas(&zip_bytes)),
            Err(Reserva("nome de entrada repetido"))
        ));

        let nome = "a".repeat(511);
        let zip_bytes = write_zip(&[(nome.as_str(), b"x".as_slice())]);
        assert!(conferir_entradas(&estatisticas(&zip_bytes)).is_ok());
    }

    #[test]
    fn entradas_demais_pedem_reserva() {
        let no_limite: Vec<ZipFileStat> = (0..65535)
            .map(|i| com_nome(format!("e{i}").into_bytes()))
            .collect();
        assert!(conferir_entradas(&no_limite).is_ok());
        let demais: Vec<ZipFileStat> = (0..65536)
            .map(|i| com_nome(format!("e{i}").into_bytes()))
            .collect();
        assert!(matches!(
            conferir_entradas(&demais),
            Err(Reserva("ZIP com entradas demais"))
        ));
    }

    /// Um registro TLV de teste: etiqueta de dois bytes, tamanho do corpo em u32 little-endian e o corpo.
    fn registro(etiqueta: [u8; 2], corpo: &[u8]) -> Vec<u8> {
        let mut r = etiqueta.to_vec();
        r.extend_from_slice(&(corpo.len() as u32).to_le_bytes());
        r.extend_from_slice(corpo);
        r
    }

    /// Um F901 com um componente (7C15) pelo caminho 7017 > 7117: sai do modelo ao enxugar.
    fn f901_com_componente() -> Vec<u8> {
        let componente = registro([0x7C, 0x15], &[]);
        let f7117 = registro([0x71, 0x17], &componente);
        let f7017 = registro([0x70, 0x17], &f7117);
        registro([0xF9, 0x01], &f7017)
    }

    #[test]
    fn registro_f401_unico_depois_de_enxugar_pede_reserva() {
        let f401_vazio = registro([0xF4, 0x01], &[]);
        let sem_embrulho = [f901_com_componente(), f401_vazio.clone()].concat();
        assert!(matches!(
            enxugar_modelo(&sem_embrulho),
            Err(Reserva("registro único depois de enxugar"))
        ));

        // Com embrulho, o F401 que sobra é só o conteúdo do embrulho: não pede reserva.
        let dentro = [f901_com_componente(), f401_vazio].concat();
        let embrulhado = registro([0xF4, 0x01], &dentro);
        assert!(enxugar_modelo(&embrulhado).is_ok());
    }

    #[test]
    fn mesma_imagem_em_66_materiais_passa() {
        let png = png_de_cor([1, 2, 3]);
        let nomes: Vec<String> = (0..66).map(|i| format!("materials/t{i}.png")).collect();
        let entradas: Vec<(&str, &[u8])> =
            nomes.iter().map(|n| (n.as_str(), png.as_slice())).collect();
        let zip_bytes = write_zip(&entradas);
        let zip = ZipArchive::new(&zip_bytes).expect("zip de teste");
        let o = ParseOptions::default();
        let mut guardadas = Guardadas::default();
        // Conteúdo igual não é conferência errada: nenhuma passa do limite, e todas levam a mesma marca.
        let mut marcas = Vec::new();
        for i in 0..66u32 {
            let st = zip.stat(i).expect("entrada");
            let conteudo = zip.extract(i).expect("conteúdo");
            let marca = marca_da_imagem(&zip, &st, &conteudo, "image/png", &o, &mut guardadas)
                .unwrap_or_else(|_| panic!("imagem {i} deve passar"));
            marcas.push(marca);
        }
        assert!(marcas.iter().all(|m| *m == marcas[0]));
        assert_eq!(guardadas.conferencias_erradas, 0);
    }

    #[test]
    fn conferencias_erradas_demais_pedem_reserva() {
        // 65 entradas de conteúdo diferente da última, que é a imagem conferida.
        let outras: Vec<Vec<u8>> = (0..65u8).map(|i| png_de_cor([i, 0, 0])).collect();
        let proxima = png_de_cor([1, 2, 3]);
        let nomes: Vec<String> = (0..66).map(|i| format!("materials/t{i}.png")).collect();
        let mut entradas: Vec<(&str, &[u8])> = nomes[..65]
            .iter()
            .zip(outras.iter())
            .map(|(n, c)| (n.as_str(), c.as_slice()))
            .collect();
        entradas.push((nomes[65].as_str(), proxima.as_slice()));
        let zip_bytes = write_zip(&entradas);
        let zip = ZipArchive::new(&zip_bytes).expect("zip de teste");
        let o = ParseOptions::default();
        let st = zip.stat(65).expect("entrada");
        let conteudo = zip.extract(65).expect("conteúdo");
        // Vistas montadas à mão: mesmo crc e tamanho da próxima, apontando para entradas de outro conteúdo.
        let vistas_com = |n: u32| -> Vec<Vista> {
            (0..n)
                .map(|i| Vista {
                    crc: st.crc32,
                    tamanho: st.uncomp_size,
                    entrada: i,
                    numero: i as usize,
                })
                .collect()
        };

        // 64 conferências erradas: ainda passa, e a imagem nova ganha marca própria.
        let mut com_64 = Guardadas {
            vistas: vistas_com(64),
            ..Default::default()
        };
        assert!(marca_da_imagem(&zip, &st, &conteudo, "image/png", &o, &mut com_64).is_ok());
        assert_eq!(com_64.conferencias_erradas, 64);

        // A 65ª conferência errada pede reserva.
        let mut com_65 = Guardadas {
            vistas: vistas_com(65),
            ..Default::default()
        };
        assert!(matches!(
            marca_da_imagem(&zip, &st, &conteudo, "image/png", &o, &mut com_65),
            Err(Reserva("imagens demais com a mesma conferência"))
        ));
    }

    #[test]
    fn classico_e_lixo_pedem_reserva() {
        assert!(matches!(
            enxugar(b"nada", &ParseOptions::default()),
            Err(Reserva(_))
        ));

        let mut classico = openskp::create::create();
        classico
            .add_face(
                &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
                &FaceOptions::default(),
            )
            .expect("face do clássico");
        let bytes = classico.to_bytes().expect("gerar o clássico");
        assert!(matches!(
            enxugar(&bytes, &ParseOptions::default()),
            Err(Reserva(_))
        ));
    }
}
