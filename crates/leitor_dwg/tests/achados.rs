//! Achados sobre a `acadrust 0.6.9`, com reprodução fixa. Descrição completa (arquivo, linha,
//! causa, sugestão de correção) em `docs/leitor-dwg-achados.md`.
//!
//! Cada achado tem duas partes:
//!
//! - um teste que **passa** e prova a garantia do **nosso** pacote diante do problema (o
//!   `ler_bytes` devolve `Ok` ou `Err` no prazo, sem derrubar o processo);
//! - a reprodução estrita do defeito da `acadrust`, marcada com `#[ignore]` **e o motivo**: ela
//!   falha enquanto a biblioteca não for corrigida. Rodar: `cargo test -p leitor_dwg --test
//!   achados -- --ignored`. Os ignorados não são escondidos: aparecem na lista do `cargo test`.

mod comum;

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use acadrust::entities::{EntityType, MText};
use acadrust::io::dwg::decompressor_ac21::decompress_ac21;
use acadrust::io::dwg::dwg21_metadata::Dwg21CompressedMetadata;
use acadrust::io::dwg::reed_solomon::{
    RS_SYSTEM_PRIM_POLY, reed_solomon_decode, reed_solomon_encode,
};
use acadrust::notification::NotificationType;
use acadrust::types::DxfVersion;
use acadrust::types::Vector3;
use acadrust::{CadDocument, DwgReadOptions, DwgReader};
use comum::{documento_de_teste, documento_grande, gravar_dwg, opcoes_de_teste, opcoes_padrao};
use leitor_dwg::{Erro, Opcoes, ler_bytes};

/// Folga entre o `tempo_maximo` e a volta de `ler_bytes` (agendamento, criação da thread).
const MARGEM: Duration = Duration::from_secs(2);

// ---------------------------------------------------------------------------------------------
// Achado 1: lentidão por contagem de vértices absurda
// ---------------------------------------------------------------------------------------------

/// DWG 2018 de 62.732 bytes (gravação determinística) com a contagem de vértices de uma
/// polilinha trocada por `FFFFFFFF`. Ver o achado 1 do documento.
fn dwg_com_contagem_absurda_de_vertices() -> Vec<u8> {
    let mut bytes = gravar_dwg(&documento_grande(DxfVersion::AC1032, 400)).unwrap();
    assert_eq!(
        bytes.len(),
        62732,
        "o gerador mudou: ajuste o deslocamento da reprodução"
    );
    bytes[0x6E8A..0x6E8E].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    bytes
}

/// Garantia do nosso pacote (passa): mesmo com o arquivo que prende a `acadrust` por segundos,
/// `ler_bytes` volta em até `tempo_maximo` + margem, com `Ok` ou `Err`, sem derrubar o processo.
/// Com 0,5 s de limite a leitura (3 s) não acaba a tempo e vira `TempoEsgotado`; se um dia a
/// `acadrust` for corrigida e terminar antes, o `Ok` também serve.
#[test]
fn contagem_absurda_de_vertices_volta_no_prazo_com_ok_ou_erro() {
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(500),
        ..opcoes_de_teste()
    };
    let inicio = Instant::now();
    let resultado = ler_bytes(dwg_com_contagem_absurda_de_vertices(), &opcoes);
    let tempo = inicio.elapsed();
    println!(
        "voltou em {tempo:?}: {:?}",
        resultado.as_ref().map(|_| ()).map_err(|e| e.to_string())
    );
    assert!(
        tempo < opcoes.tempo_maximo + MARGEM,
        "ler_bytes levou {tempo:?} (limite {:?} + margem {MARGEM:?})",
        opcoes.tempo_maximo
    );
    match resultado {
        Ok(_) | Err(Erro::TempoEsgotado { .. } | Erro::Danificado { .. }) => {}
        Err(outro) => panic!("erro inesperado: {outro}"),
    }
}

/// REPRODUÇÃO do achado 1 (falha até a `acadrust` ser corrigida): o mesmo arquivo, com o limite
/// de 30 s do produto, deveria abrir (ou falhar) em menos de 1 s, como o arquivo sem estrago
/// (uns 5 ms). Hoje leva cerca de 3 s.
///
/// Causa: `dwg_document_builder.rs`, `read_owned_vertex_handles` (linha ~427, usada em 4967,
/// 4983, 5210 e 5674) só limita a contagem de handles a `1 << 24` por registro, sem olhar quantos
/// bits ainda restam no registro. Pilha no momento da lentidão: `read_owned_vertex_handles(
/// owned_count = 1080074240)` -> `DwgMergedReader::read_handle`.
#[test]
#[ignore = "bug da acadrust 0.6.9: contagem de vértices sem checar os bits restantes (read_owned_vertex_handles); ver docs/leitor-dwg-achados.md, achado 1"]
fn contagem_absurda_de_vertices_nao_prende_a_leitura() {
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_secs(30),
        ..opcoes_de_teste()
    };
    let inicio = Instant::now();
    let resultado = ler_bytes(dwg_com_contagem_absurda_de_vertices(), &opcoes);
    let tempo = inicio.elapsed();
    println!(
        "resultado em {tempo:?}: {:?}",
        resultado.as_ref().map(|_| ()).map_err(|e| e.to_string())
    );
    assert!(
        !matches!(resultado, Err(Erro::TempoEsgotado { .. })),
        "a leitura passou do limite com um arquivo de 62 KB"
    );
    assert!(
        tempo < Duration::from_secs(1),
        "um arquivo de 62 KB com um campo estragado levou {tempo:?} (o sem estrago leva uns 5 ms)"
    );
}

// ---------------------------------------------------------------------------------------------
// Achado 2: overflow no mapa de páginas do DWG 2007 (AC1021)
// ---------------------------------------------------------------------------------------------

/// Começo da área de páginas do DWG 2007 (os deslocamentos do arquivo são relativos a ele).
const INICIO_DAS_PAGINAS: usize = 0x480;
/// Bytes de dados por palavra-código Reed-Solomon nas páginas de sistema.
const BLOCO_SISTEMA: usize = 239;

fn u64_le(b: &[u8], desde: usize) -> u64 {
    u64::from_le_bytes(b[desde..desde + 8].try_into().unwrap())
}

/// Gera um DWG 2007 (AC1021) com a seção "mapa de páginas" refeita. Com `Some(tamanho)`, o
/// tamanho do primeiro registro vira esse valor (`i64::MAX` na reprodução); com `None`, o mapa
/// fica como estava (controle). O leitor da `acadrust` faz `offset += size` sem conferir
/// (`dwg_reader.rs`, `read_page_map_ac21`, linha ~2690): no segundo registro a soma estoura.
///
/// Como: usa só peças públicas da própria `acadrust`.
///
/// 1. decodifica o cabeçalho (RS de 0x400 bytes em 0x80) e o `Dwg21CompressedMetadata`;
/// 2. decodifica e descomprime o mapa de páginas, e põe `i64::MAX` no tamanho do 1º registro;
/// 3. grava o mapa de volta **sem compressão** (`tamanho comprimido == descomprimido` quer dizer
///    "guardado cru" no leitor), no fim do arquivo, e aponta o cabeçalho para ele;
/// 4. regrava o cabeçalho (metadados crus: `ComprLen` negativo), com RS.
///
/// O leitor da `acadrust` não confere a correção de erros (só reordena os bytes), então os bytes
/// de paridade não precisam bater, mas aqui são calculados mesmo assim.
fn dwg_2007_com_mapa_de_paginas(primeiro_tamanho: Option<i64>) -> Vec<u8> {
    let mut bytes = gravar_dwg(&documento_de_teste(DxfVersion::AC1021)).unwrap();
    assert_eq!(&bytes[..6], b"AC1021");

    // 1. Cabeçalho.
    let mut decodificado = vec![0u8; 3 * BLOCO_SISTEMA];
    reed_solomon_decode(&bytes[0x80..0x480], &mut decodificado, 3, BLOCO_SISTEMA);
    let comprimento = i32::from_le_bytes(decodificado[24..28].try_into().unwrap());
    let mut cru = vec![0u8; 0x110];
    if comprimento < 0 {
        let n = comprimento.unsigned_abs() as usize;
        cru[..n.min(0x110)].copy_from_slice(&decodificado[32..32 + n.min(0x110)]);
    } else {
        decompress_ac21(&decodificado, 32, comprimento as u32, &mut cru);
    }
    let mut metadados = Dwg21CompressedMetadata::from_bytes(&cru).expect("metadados");

    // 2. Mapa de páginas (mesma conta do `get_page_buffer` da `acadrust`).
    let comprimido = metadados.pages_map_size_compressed;
    let descomprimido = metadados.pages_map_size_uncompressed as usize;
    let alinhado = ((comprimido + 7) & 0xFFFF_FFF8) as usize;
    let total = alinhado * metadados.pages_map_correction_factor as usize;
    let fator = total.div_ceil(BLOCO_SISTEMA);
    let inicio = INICIO_DAS_PAGINAS + metadados.pages_map_offset as usize;
    let mut sem_rs = vec![0u8; total];
    reed_solomon_decode(
        &bytes[inicio..inicio + fator * 255],
        &mut sem_rs,
        fator,
        BLOCO_SISTEMA,
    );
    let mut mapa = vec![0u8; descomprimido];
    if comprimido as usize == descomprimido {
        mapa.copy_from_slice(&sem_rs[..descomprimido]);
    } else {
        let mut origem = sem_rs.clone();
        origem.resize(origem.len() + 64, 0);
        let mut destino = vec![0u8; descomprimido + 64];
        decompress_ac21(&origem, 0, comprimido as u32, &mut destino);
        mapa.copy_from_slice(&destino[..descomprimido]);
    }
    // Registros de 16 bytes: tamanho (i64) e id (i64). O primeiro passa a ser gigante.
    let id_do_primeiro = i64::from_le_bytes(mapa[8..16].try_into().unwrap());
    assert!(id_do_primeiro != 0, "o mapa de páginas não tem registros");
    assert!(
        mapa.len() >= 32 && u64_le(&mapa, 16) != 0,
        "é preciso um segundo registro para a soma estourar"
    );
    if let Some(tamanho) = primeiro_tamanho {
        mapa[0..8].copy_from_slice(&tamanho.to_le_bytes());
    }

    // 3. Mapa cru no fim do arquivo.
    let novo_total = ((descomprimido + 7) & !7) * metadados.pages_map_correction_factor as usize;
    let novo_fator = novo_total.div_ceil(BLOCO_SISTEMA);
    let mut preenchido = vec![0u8; novo_fator * BLOCO_SISTEMA];
    preenchido[..descomprimido].copy_from_slice(&mapa);
    let mut codificado = vec![0u8; novo_fator * 255];
    reed_solomon_encode(
        &preenchido,
        &mut codificado,
        novo_fator,
        BLOCO_SISTEMA,
        RS_SYSTEM_PRIM_POLY,
    );
    let novo_deslocamento = bytes.len() - INICIO_DAS_PAGINAS;
    bytes.extend_from_slice(&codificado);
    metadados.pages_map_offset = novo_deslocamento as u64;
    metadados.pages_map_size_compressed = descomprimido as u64;

    // 4. Cabeçalho com metadados crus.
    let mut novo = vec![0u8; 3 * BLOCO_SISTEMA];
    novo[..24].copy_from_slice(&decodificado[..24]);
    novo[24..28].copy_from_slice(&(-0x110_i32).to_le_bytes());
    novo[28..32].copy_from_slice(&0x110_i32.to_le_bytes());
    novo[32..32 + 0x110].copy_from_slice(&metadados.to_bytes());
    let mut codificado_cabecalho = vec![0u8; 3 * 255];
    reed_solomon_encode(
        &novo,
        &mut codificado_cabecalho,
        3,
        BLOCO_SISTEMA,
        RS_SYSTEM_PRIM_POLY,
    );
    bytes[0x80..0x80 + 3 * 255].copy_from_slice(&codificado_cabecalho);
    bytes
}

/// Controle da reprodução: o mesmo caminho (mapa cru no fim do arquivo, cabeçalho refeito), mas
/// sem estragar o tamanho, abre normalmente com todas as entidades. Prova que a falha do teste
/// seguinte vem do `i64::MAX` e não da montagem do arquivo.
#[test]
fn mapa_de_paginas_ac1021_refeito_sem_estrago_continua_abrindo() {
    let original = gravar_dwg(&documento_de_teste(DxfVersion::AC1021)).unwrap();
    let refeito = dwg_2007_com_mapa_de_paginas(None);
    assert_ne!(refeito, original, "o arquivo deveria ter sido refeito");
    let esperado = ler_bytes(original, &opcoes_de_teste()).expect("o DWG 2007 gerado abre");
    let lido = ler_bytes(refeito, &opcoes_de_teste()).expect("o DWG 2007 refeito abre");
    assert_eq!(
        lido.relatorio.total_entidades(),
        esperado.relatorio.total_entidades()
    );
    assert_eq!(lido.relatorio.erros_recuperados, 0);
}

/// Garantia do nosso pacote (passa): o mapa de páginas com tamanho `i64::MAX` vira `Err`, nunca
/// `Ok` com lixo nem queda do processo.
///
/// - Com a verificação de overflow ligada (debug e `cargo test`), `offset += size` dá panic;
///   a própria `acadrust` captura e devolve `DxfError::Parse("DWG reader failed: attempt to add
///   with overflow")`, que vira `Erro::Danificado`. O panic ainda imprime uma mensagem no
///   erro padrão (o hook de panic do processo), sem derrubar nada.
/// - Sem a verificação (release) a soma dá a volta em silêncio e a leitura segue com posições
///   erradas até falhar mais adiante (seção não encontrada): também `Err`, mas com uma causa
///   que não aponta para o mapa de páginas.
#[test]
fn mapa_de_paginas_ac1021_estourado_vira_erro() {
    let inicio = Instant::now();
    let resultado = ler_bytes(
        dwg_2007_com_mapa_de_paginas(Some(i64::MAX)),
        &opcoes_de_teste(),
    );
    let tempo = inicio.elapsed();
    println!(
        "voltou em {tempo:?}: {:?} / {:?}",
        resultado.as_ref().map(|_| ()).map_err(|e| e.to_string()),
        resultado.as_ref().err().and_then(|e| e.detalhe_tecnico())
    );
    assert!(tempo < Duration::from_secs(10), "levou {tempo:?}");
    assert!(
        matches!(resultado, Err(Erro::Danificado { .. })),
        "deveria ser Err(Danificado), veio {:?}",
        resultado.map(|_| ())
    );
}

/// REPRODUÇÃO do achado 2 (falha até a `acadrust` ser corrigida): a leitura direta pela
/// `acadrust` deveria recusar o mapa de páginas com um erro de validação que cite o mapa de
/// páginas. Hoje: em debug o erro vem de um panic capturado por ela ("attempt to add with
/// overflow"); em release a soma dá a volta e o erro aparece só depois, em outra seção.
///
/// Causa: `dwg_reader.rs`, `read_page_map_ac21`, linha ~2690: `offset += size`, com `size` lido
/// do arquivo (`i64`), sem `checked_add` (os tamanhos do cabeçalho passam por `size_from_file`,
/// os deste laço não).
/// Correção sugerida: `offset = offset.checked_add(size).ok_or_else(|| DxfError::InvalidFormat(
/// "AC21 page map: size overflow".into()))?` e recusar `size < 0`.
#[test]
#[ignore = "bug da acadrust 0.6.9: `offset += size` sem checagem no mapa de páginas AC1021 (dwg_reader.rs:2690); ver docs/leitor-dwg-achados.md, achado 2"]
fn mapa_de_paginas_ac1021_estourado_e_recusado_com_erro_de_validacao() {
    let bytes = dwg_2007_com_mapa_de_paginas(Some(i64::MAX));
    let mut leitor = DwgReader::from_stream_with_options(
        Cursor::new(bytes),
        acadrust::DwgReadOptions::failsafe(),
    );
    let resultado = catch_unwind(AssertUnwindSafe(|| leitor.read()));
    let erro = match resultado {
        Ok(Ok(_)) => panic!("a acadrust devolveu Ok para um mapa de páginas impossível"),
        Ok(Err(e)) => e.to_string(),
        Err(_) => panic!("a acadrust deu panic no mapa de páginas"),
    };
    assert!(
        erro.to_lowercase().contains("page map") && !erro.contains("DWG reader failed"),
        "o erro deveria ser de validação e citar o mapa de páginas, veio: {erro}"
    );
}

// ---------------------------------------------------------------------------------------------
// Achado 3: modo tolerante devolve Ok com documento vazio quando nem o cabeçalho foi lido
// ---------------------------------------------------------------------------------------------

/// Um DWG 2018 válido cortado depois dos primeiros 256 bytes: a assinatura "AC1032" está lá,
/// mas nenhuma seção pode ser lida.
fn dwg_cortado_no_cabecalho() -> Vec<u8> {
    let mut bytes = gravar_dwg(&documento_de_teste(DxfVersion::AC1032)).unwrap();
    bytes.truncate(0x100);
    bytes
}

/// Garantia do nosso pacote (passa): arquivo cortado no cabeçalho vira `Err`, não um desenho
/// vazio "aberto com sucesso". `lib.rs` (`montar_leitura`) confere
/// `ReadStats::has_usable_drawing_data()` e traduz o motivo das notificações.
#[test]
fn arquivo_cortado_no_cabecalho_vira_erro_e_nao_desenho_vazio() {
    let resultado = ler_bytes(dwg_cortado_no_cabecalho(), &opcoes_de_teste());
    match resultado {
        Err(Erro::Danificado { .. }) => {}
        outro => panic!("deveria ser Err(Danificado), veio {:?}", outro.map(|_| ())),
    }
}

/// REPRODUÇÃO do achado 3 (falha até a `acadrust` ser corrigida): no modo tolerante
/// (`DwgReadOptions::failsafe()`), `DwgReader::read()` devolve `Ok(documento)` vazio, com o
/// motivo só em `document.notifications` (um item do tipo `Error`). Quem não olha as
/// notificações vê "desenho vazio" em vez de "arquivo ilegível".
///
/// Sugestão: devolver `Err` quando nem o cabeçalho ou a lista de objetos foi lida (o próprio
/// `ReadStats::has_usable_drawing_data()` já sabe), ou ao menos dar um `read()` que devolva
/// `Result<(CadDocument, ReadStats)>` com isso exposto.
#[test]
#[ignore = "bug da acadrust 0.6.9: o modo tolerante devolve Ok com documento vazio quando o cabeçalho não pôde ser lido (motivo só em notifications); ver docs/leitor-dwg-achados.md, achado 3"]
fn modo_tolerante_sem_cabecalho_devolve_erro_na_acadrust() {
    let mut leitor = DwgReader::from_stream_with_options(
        Cursor::new(dwg_cortado_no_cabecalho()),
        DwgReadOptions::failsafe(),
    );
    match leitor.read() {
        Err(_) => {}
        Ok(documento) => {
            let erros: Vec<_> = documento
                .notifications
                .iter()
                .filter(|n| n.notification_type == NotificationType::Error)
                .map(|n| n.message.clone())
                .collect();
            panic!(
                "a acadrust devolveu Ok com {} entidades e {} notificação(ões) de erro: {erros:?}",
                documento.entities().count(),
                erros.len()
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Achado 4: o cancelamento só é visto em poucos pontos da leitura
// ---------------------------------------------------------------------------------------------

/// Desenho pequeno em registros e grande depois de descomprimido: uma MTEXT de 32 MB de
/// texto repetido (o arquivo fica com uns 500 KB) e 3000 linhas.
fn dwg_de_descompressao_pesada() -> Vec<u8> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut texto = MText::with_value("x", Vector3::ZERO);
    texto.value = "a".repeat(32 * 1024 * 1024);
    doc.add_entity(EntityType::MText(Box::new(texto))).unwrap();
    for i in 0..3000 {
        let x = f64::from(i);
        doc.add_entity(EntityType::Line(acadrust::entities::Line::from_coords(
            x, 0.0, 0.0, x, 10.0, 0.0,
        )))
        .unwrap();
    }
    gravar_dwg(&doc).unwrap()
}

fn opcoes_grandes() -> Opcoes {
    Opcoes {
        total_descomprimido_maximo: 512 * 1024 * 1024,
        ..opcoes_padrao()
    }
}

/// Garantia do nosso pacote (passa): mesmo com a descompressão que a `acadrust` não deixa
/// cancelar, o chamador volta em até `tempo_maximo` + margem (a leitura segue na thread própria e
/// termina sozinha).
#[test]
fn descompressao_pesada_nao_prende_o_chamador() {
    let bytes = dwg_de_descompressao_pesada();
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(100),
        ..opcoes_grandes()
    };
    let inicio = Instant::now();
    let resultado = ler_bytes(bytes, &opcoes);
    let tempo = inicio.elapsed();
    println!(
        "voltou em {tempo:?}: {:?}",
        resultado.as_ref().map(|_| ()).map_err(|e| e.to_string())
    );
    assert!(tempo < opcoes.tempo_maximo + MARGEM, "levou {tempo:?}");
    match resultado {
        Ok(_) | Err(Erro::TempoEsgotado { .. }) => {}
        Err(outro) => panic!("erro inesperado: {outro}"),
    }
}

/// Lê pela `acadrust` e, se `pedir_cancelamento` for `Some(espera)`, pede o cancelamento
/// `espera` depois do aviso de progresso 50 (o último antes da descompressão das seções), como
/// faz o `leitor_dwg` quando o tempo máximo acaba: uma bandeira que o callback de progresso
/// consulta e, vendo-a ligada, sai por `resume_unwind`. Devolve o tempo total da leitura.
fn tempo_da_leitura(bytes: &[u8], pedir_cancelamento: Option<Duration>) -> Duration {
    let bandeira = Arc::new(AtomicBool::new(false));
    let vista = Arc::clone(&bandeira);
    let mut leitor = DwgReader::from_stream_with_options(
        Cursor::new(bytes.to_vec()),
        DwgReadOptions::failsafe()
            .with_max_decompressed_bytes(512 * 1024 * 1024)
            .with_max_section_bytes(512 * 1024 * 1024),
    );
    leitor.set_progress_callback(Arc::new(move |valor| {
        if valor == 50
            && let Some(espera) = pedir_cancelamento
        {
            let bandeira = Arc::clone(&bandeira);
            std::thread::spawn(move || {
                std::thread::sleep(espera);
                bandeira.store(true, Ordering::Relaxed);
            });
        }
        if vista.load(Ordering::Relaxed) {
            resume_unwind(Box::new(()));
        }
    }));
    let inicio = Instant::now();
    let _ = leitor.read();
    inicio.elapsed()
}

/// REPRODUÇÃO do achado 4 (falha até a `acadrust` ser corrigida): o callback de progresso é
/// chamado só nas fases (0, 20, 30, 40, 50, 55, 75...) e a cada lote de 2048 registros. A
/// descompressão das seções, que acontece entre os avisos 50 e 55, e o mapa de objetos não o
/// consultam. Pedir o cancelamento 10 ms depois do aviso 50 (o último antes da fase pesada)
/// deveria fazer a leitura voltar logo; hoje ela só vê o pedido no aviso 55, depois de gastar
/// uns 85% do tempo normal.
///
/// Sugestão: dar à leitura uma bandeira de cancelamento (por exemplo `Arc<AtomicBool>` nas
/// opções) conferida nos laços de descompressão, na montagem do mapa de objetos e nos laços de
/// registro; ou chamar o callback também dentro desses laços.
#[test]
#[ignore = "limitação da acadrust 0.6.9: descompressão das seções e mapa de objetos não consultam o callback de progresso, então o cancelamento não os interrompe; ver docs/leitor-dwg-achados.md, achado 4"]
fn cancelar_durante_a_descompressao_devolve_rapido() {
    let bytes = dwg_de_descompressao_pesada();
    let normal = tempo_da_leitura(&bytes, None);
    let cancelado = tempo_da_leitura(&bytes, Some(Duration::from_millis(10)));
    println!(
        "leitura normal {normal:?}; cancelamento pedido 10 ms depois do aviso 50: {cancelado:?}"
    );
    assert!(
        cancelado < normal / 2,
        "o cancelamento pedido durante a descompressão só foi visto depois de {cancelado:?} (leitura normal: {normal:?})"
    );
}
