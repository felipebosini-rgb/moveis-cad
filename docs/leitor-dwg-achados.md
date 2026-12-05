# Achados sobre a acadrust 0.6.9 (etapa 0 do leitor de DWG)

Este documento reúne os problemas que a bateria de `crates/leitor_dwg` encontrou na biblioteca **acadrust 0.6.9** (MPL-2.0, versão fixada em `=0.6.9`). A biblioteca **não é modificada**: cada achado tem arquivo e linha (do código-fonte da 0.6.9), causa, reprodução por teste e sugestão de correção. As linhas valem só para a 0.6.9.

Como rodar as reproduções (todas ficam fora do `cargo test` comum, marcadas com `#[ignore = "..."]`, e falham enquanto o problema existir):

```
cargo test -p leitor_dwg --test achados -- --ignored
```

Cada achado também tem um teste que **passa** e prova a garantia do nosso pacote diante do problema (o `ler_bytes` volta no prazo, com `Ok` ou `Err`, sem derrubar o processo). Todos estão em `crates/leitor_dwg/tests/achados.rs`.

| # | Achado | Gravidade | Teste que passa (nossa garantia) | Reprodução estrita (`#[ignore]`) |
|---|---|---|---|---|
| 1 | Lentidão e memória por contagem de vértices sem checar os bits restantes | **alta** (um arquivo de 62 KB chega a 1,78 GB de memória; repetido, derruba o processo por falta de memória; mitigado pelo limite de leituras simultâneas) | `contagem_absurda_de_vertices_volta_no_prazo_com_ok_ou_erro` | `contagem_absurda_de_vertices_nao_prende_a_leitura` |
| 2 | Overflow no mapa de páginas do DWG 2007 (AC1021) | baixa (vira erro, mas pelo motivo errado) | `mapa_de_paginas_ac1021_estourado_vira_erro` | `mapa_de_paginas_ac1021_estourado_e_recusado_com_erro_de_validacao` |
| 3 | Modo tolerante devolve `Ok` com documento vazio quando nem o cabeçalho foi lido | média (engana quem não olha as notificações) | `arquivo_cortado_no_cabecalho_vira_erro_e_nao_desenho_vazio` | `modo_tolerante_sem_cabecalho_devolve_erro_na_acadrust` |
| 4 | Cancelamento só chega via callback de progresso, em poucos pontos | baixa (não prende o chamador, mas a thread continua gastando CPU e memória; ver achado 1) | `descompressao_pesada_nao_prende_o_chamador` (e `tests/cancelamento.rs`) | `cancelar_durante_a_descompressao_devolve_rapido` |
| 5 | Estilo de cota: o nome do estilo de texto é ignorado na gravação (só vale o handle) | baixa (armadilha de API) | `a6_estilo_de_cota_so_com_o_nome_do_estilo_de_texto` (diferença conhecida) | não se aplica |

Observações sem gravidade (comportamentos que o teste de comportamento `tests/especificacao.rs` documenta, não são bugs) estão no fim, na seção "Outras observações".

---

## Achado 1: lentidão e memória por contagem de vértices sem checar os bits restantes

**Onde:** `src/io/dwg/dwg_document_builder.rs`, função `read_owned_vertex_handles` (linha 427), chamada nas linhas 4967, 4983, 5210 e 5674.

```rust
fn read_owned_vertex_handles(reader: &mut DwgMergedReader, owned_count: i32) -> Vec<u64> {
    (0..owned_count.clamp(0, 1 << 24))
        .map(|_| reader.read_handle())
        .collect()
}
```

**Causa:** o número de handles de filhos de uma polilinha (`owned_count`) vem do arquivo e só é limitado a `1 << 24` (16,7 milhões). O laço **não olha quantos bits ainda restam no registro**: a leitura de handles além do fim do registro não gera erro (a pilha da lentidão está dentro de `read_handle`), então o laço roda as 16,7 milhões de vezes e monta um `Vec<u64>` de até 134 MB por registro. Isso acontece por registro estragado, e dentro do `catch_unwind` de cada registro, sem consultar o callback de progresso. Vários registros estragados no mesmo arquivo somam.

**Efeito medido:** arquivo de 62 KB com um campo estragado leva cerca de 3 s (acadrust otimizada) ou 16 s (sem otimizar), contra 5 ms do arquivo íntegro. Nos testes de arquivos estragados (`tests/estragados.rs`) apareceram leituras de 10 s a mais de 30 s. **Memória:** o pico de memória residente do processo chegou a **1,78 GB (1.784 MB)** a partir desse arquivo de 62 KB, **fora do limite de 2 GB de descompressão** (que só vale para os buffers das seções, não para os `Vec` que a montagem dos registros aloca). Com o tempo máximo de 100 ms, o chamador volta em 100 ms, mas a thread continua viva por mais cerca de 3 s; 16 tentativas seguidas (o "abrir de novo") deixaram 16 threads vivas, 3,7 GB medidos e o processo **morto pelo sistema por falta de memória** (OOM). Para o produto, isso é queda do programa, não só lentidão: por isso a gravidade é **alta**. Falta de memória não é pega por `catch_unwind`.

**Reprodução:** `documento_grande(AC1032, 400)` (62.732 bytes, gravação determinística) com os 4 bytes no deslocamento `0x6E8A` trocados por `FF FF FF FF`. Pilha na lentidão: `read_owned_vertex_handles(owned_count = 1080074240)` -> `DwgMergedReader::read_handle`.

- Teste que passa: `contagem_absurda_de_vertices_volta_no_prazo_com_ok_ou_erro` (limite de 0,5 s: o chamador volta com `TempoEsgotado` em cerca de 0,5 s).
- Reprodução estrita: `contagem_absurda_de_vertices_nao_prende_a_leitura` (espera menos de 1 s; hoje leva cerca de 3 s).

**Nosso contorno:** o `tempo_maximo` devolve o controle ao chamador. A thread de leitura **não pode ser interrompida** (esse laço não consulta o cancelamento) e continua gastando CPU e memória até o fim do laço (achado 4). Para a memória não se acumular, um contador global de leituras ativas (`leituras_em_andamento()`, que inclui as threads soltas depois de um tempo esgotado) recusa novas leituras com `Erro::Ocupado` ("uma leitura anterior de .dwg ainda está terminando; tente de novo em alguns segundos") enquanto `Opcoes::leituras_simultaneas_maximas` (padrão 1) estiver cheio. Isto limita o estrago a **uma** thread solta de cada vez (até cerca de 1,8 GB neste arquivo), mas **não o elimina**: um único arquivo assim ainda pode custar esse tanto de memória num computador pequeno. Teste: `tests/ocupado.rs`.

**Sugestão de correção:** limitar `owned_count` pelo que cabe no registro (cada handle ocupa pelo menos um byte, então `owned_count <= bits_restantes / 8`), recusar com erro quando a contagem excede isso, e só então alocar. Vale o mesmo cuidado para as outras contagens lidas do arquivo e usadas em `Vec::with_capacity` ou em laços.

---

## Achado 2: overflow no mapa de páginas do DWG 2007 (AC1021)

**Onde:** `src/io/dwg/dwg_reader.rs`, função `read_page_map_ac21`, linha 2690:

```rust
let size = cursor.read_i64::<LittleEndian>()?;
let id = cursor.read_i64::<LittleEndian>()?;
...
info.page_records.insert(ind as i32, (offset, size));
offset += size;   // linha 2690, sem checagem
```

**Causa:** `size` vem do arquivo (`i64`, aceita negativos e valores gigantes) e é somado a `offset` sem `checked_add`. Também `ind as i32` trunca o id. Os tamanhos do **cabeçalho** do mesmo mapa passam por `size_from_file`; os do laço, não.

**Efeito:**

- em **debug e em `cargo test`** (verificação de overflow ligada) o `+=` dá panic; a própria acadrust captura e devolve `Parse error: DWG reader failed: attempt to add with overflow` (o hook de panic ainda imprime uma mensagem no erro padrão);
- em **release** a soma dá a volta em silêncio, e a leitura segue com posições erradas até falhar mais adiante, com um erro que não tem relação com a causa (`Section 'AcDb:Classes' not found in file`).

**Reprodução (determinística, a partir de um DWG 2007 gerado):** `dwg_2007_com_mapa_de_paginas(Some(i64::MAX))` em `tests/achados.rs`. Gera o DWG 2007 pelo gravador da acadrust, decodifica o cabeçalho (Reed-Solomon, `Dwg21CompressedMetadata`), decodifica e descomprime o mapa de páginas, troca o tamanho do primeiro registro por `i64::MAX`, grava o mapa de volta cru (tamanho comprimido igual ao descomprimido) no fim do arquivo e refaz o cabeçalho. Só peças públicas da própria acadrust. O teste `mapa_de_paginas_ac1021_refeito_sem_estrago_continua_abrindo` usa a mesma montagem sem estragar o tamanho e prova que o arquivo refeito abre normalmente.

- Teste que passa: `mapa_de_paginas_ac1021_estourado_vira_erro` (vira `Err(Danificado)`; não derruba).
- Reprodução estrita: `mapa_de_paginas_ac1021_estourado_e_recusado_com_erro_de_validacao` (espera um erro de validação que cite o mapa de páginas, sem panic capturado).

**Sugestão de correção:**

```rust
offset = offset.checked_add(size).ok_or_else(|| {
    DxfError::InvalidFormat("AC21 page map: size overflow".into())
})?;
```

e recusar `size < 0` e ids fora de `i32`.

---

## Achado 3: modo tolerante devolve `Ok` com documento vazio quando nem o cabeçalho foi lido

**Onde:** `src/io/dwg/dwg_reader.rs`, `read_with_stats`, ramo `Err(e) if failsafe` da leitura do cabeçalho (linha 1366): grava a notificação de erro `file-header-read-failed`, monta `CadDocument::default()` e devolve `Ok(ReadOutcome)`. `read()` (linha 1086) é `read_with_stats().map(|o| o.document)`, ou seja, **descarta o `ReadStats`** que sabe que não há dados (`has_usable_drawing_data() == false`, `src/io/read.rs:169`). O mesmo vale para a leitura do R12 (linha 1298).

**Causa:** o motivo da falha fica **só em `document.notifications`**. Quem chama `read()` no modo `failsafe()` e não procura um item do tipo `Error` nas notificações recebe `Ok` com um desenho de zero entidades: "desenho vazio" no lugar de "arquivo ilegível". Qualquer arquivo cortado, vazio depois da assinatura ou com o cabeçalho estragado cai aqui (verificado com cortes em 0x20, 0x80, 0x100, 0x200, 0x400, 0x800 bytes e com zeros desde 0x80).

**Reprodução:** DWG 2018 válido cortado em 0x100 bytes (`dwg_cortado_no_cabecalho`).

- Teste que passa: `arquivo_cortado_no_cabecalho_vira_erro_e_nao_desenho_vazio` (o `leitor_dwg` usa `read_with_stats` e confere `has_usable_drawing_data()`; ver `montar_leitura` em `src/lib.rs`).
- Reprodução estrita: `modo_tolerante_sem_cabecalho_devolve_erro_na_acadrust`.

**Sugestão de correção:** `read()` devolver `Err` quando `!stats.has_usable_drawing_data()`; ou renomear o comportamento atual (por exemplo, `read_lenient`) e deixar `read()` estrito; ou ao menos documentar no `failsafe()` que o chamador **precisa** conferir `ReadStats`.

---

## Achado 4: o cancelamento só chega via callback de progresso, em poucos pontos

**Onde:**

- `DwgReader::set_progress_callback` (`dwg_reader.rs:1040`) é o único gancho. O callback é `Fn(u16)` (não devolve nada), então **a única forma de interromper é dar panic** dentro dele; o `leitor_dwg` usa `std::panic::resume_unwind` (que não passa pelo hook de panic) e depende de a acadrust capturar o desvio com o `catch_unwind` externo dela.
- Os avisos são `report_progress` nas linhas 1279 (0), 1427 (20), 1461 (30), 1565 (40), 1620 (50), 1697 (930), 1761 (970), 1901 (1000) de `dwg_reader.rs`, e 1046 (55), 1205 (75), 1213 (110), 2704 (110 a 870, a cada lote da segunda passada, 512 x núcleos x 4 registros, 2048 sem a feature `parallel`), 2726 (875) e 3046 (925) de `dwg_document_builder.rs`.
- **Não consultam o callback:** a descompressão das seções (entre os avisos 50 e 55), a montagem do mapa de objetos, o laço do achado 1, e a pós-passagem entre 925 e 930.
- `read_visiting` só filtra entidades (não devolve `Break`) e `read_sharded` só para com erro do callback, depois de cada lote já decodificado.

**Efeito medido:** DWG de 560 KB que descomprime 32 MB (uma MTEXT grande): o cancelamento pedido 10 ms depois do aviso 50 só é visto no aviso 55, cerca de 85% do tempo da leitura depois (385 ms de 456 ms). Em 60.000 linhas, a pós-passagem 925 a 930 leva cerca de 20% do tempo.

**Nosso contorno:** o chamador não espera (`recv_timeout`); a thread continua até o próximo ponto de consulta e termina sozinha. Em arquivo comum, o cancelamento é visto em poucos milissegundos: `tests/cancelamento.rs` exige que a thread acabe em menos da metade do que levaria sem cancelamento (e falha se o cancelamento for removido; verificado).

- Teste que passa: `descompressao_pesada_nao_prende_o_chamador` (tempo máximo de 100 ms, o chamador volta em menos de 2,1 s).
- Reprodução estrita: `cancelar_durante_a_descompressao_devolve_rapido` (espera menos da metade do tempo normal).

**Sugestão de correção:** um sinalizador de cancelamento nas opções (`Arc<AtomicBool>`), conferido nos laços de descompressão, na montagem do mapa de objetos e nos laços de registro, devolvendo `DxfError::Cancelled`; e um callback que devolva `ControlFlow` em vez de exigir panic.

---

## Achado 5: estilo de cota ignora o nome do estilo de texto na gravação

**Onde:** `src/io/dwg/dwg_stream_writers/object_writer/mod.rs:1947` (grava `ds.dimtxsty_handle`) e `src/io/dxf/writer/section_writer.rs:1997` (grava o código 340 só `if !dimstyle.dimtxsty_handle.is_null()`). O campo `DimStyle::dimtxsty` (nome) nunca é gravado.

**Efeito:** quem monta o desenho pela API e preenche só o nome (`dimtxsty = "ROMANS"`), sem o `dimtxsty_handle`, grava um estilo de cota sem estilo de texto; ao ler de volta, ele aponta para "Standard". Acontece no DWG 2018, no DWG 2000 e no DXF. Quando os dois campos são preenchidos, tudo volta igual (caso A6).

**Reprodução:** `a6_estilo_de_cota_so_com_o_nome_do_estilo_de_texto` em `tests/especificacao.rs` (diferença conhecida registrada no teste, por formato) e, como controle, `a6_estilo_de_cota_volta_apontando_para_romans` (com handle: passa).

**Sugestão de correção:** ao gravar, resolver o nome em `document.text_styles` quando o handle for nulo (ou recusar com erro).

---

## Outras observações (não são bugs)

Registradas em `tests/especificacao.rs`, com o motivo, como diferenças conhecidas:

- **DXF regrava POLYLINE 2D simples como LWPOLYLINE** de propósito (`polyline2d_downsaves_to_lwpolyline`, `src/io/dxf/writer/section_writer.rs:52`, versão R2000 ou mais nova). Vértices, curvatura e fechamento voltam iguais; só o tipo muda. Por isso a ida e volta DWG -> DXF -> DXF de arquivos reais mostra "POLYLINE x LWPOLYLINE" quando há polilinha antiga. O DWG não passa por isso.
- **LEADER no DWG 2010 ou mais novo** não grava a altura e a largura da caixa de texto (campos só até o DWG 2007; `write_leader`, `object_writer/entities.rs:1830`): voltam 2,5 e 0.
- **ACIS (3DSOLID, REGION, BODY)** no DWG 2013 ou mais novo são gravados em binário (SAB): a leitura devolve `sab_data` e `is_binary`, não o texto SAT de origem.
- **SHAPE** no DWG guarda o número da forma, não o nome.
- **Metadados internos da leitura** (`Spline::dwg_scenario`, `MText::dwg_x_direction`) são preenchidos pela leitura de DWG e não existem no desenho de origem.
- **Cotas:** os campos `base.definition_point` e os do subtipo (`definition_point`, `angle_vertex`...) são redundantes; o gravador de DWG escreve só os do subtipo e a leitura recompõe o `base`. Quem monta cotas pela API e compara `base.definition_point` encontra diferenças que não são perda de dado.
- **Mensagens de panic no erro padrão:** mesmo quando a acadrust captura um panic e devolve `Err`, o hook de panic do processo imprime a mensagem. O `leitor_dwg` não troca o hook (decisão registrada em `lib.rs`).

---

## Rascunho de issue para o repositório da acadrust (em inglês, não publicado)

**Title:** DWG reader: unbounded vertex-handle loop, unchecked page-map offset (AC1021), failsafe `read()` returns `Ok` for unreadable files, no cancellation in decompression

**Body:**

Hi, and thanks for the library. We are evaluating acadrust 0.6.9 (default features off) as a read-only DWG loader behind a wrapper with a time limit and `catch_unwind`. While fuzzing small, valid generated files (a few bytes changed) we found four robustness problems in the DWG reader. Each one has a deterministic reproduction that we can share as a test on request.

**1. `read_owned_vertex_handles` does not check the remaining bits (slow read, big allocation)**

`src/io/dwg/dwg_document_builder.rs:427`:

```rust
fn read_owned_vertex_handles(reader: &mut DwgMergedReader, owned_count: i32) -> Vec<u64> {
    (0..owned_count.clamp(0, 1 << 24))
        .map(|_| reader.read_handle())
        .collect()
}
```

`owned_count` comes from the file and is only clamped to `1 << 24`. `read_handle()` past the end of the record does not fail (the stack of the slow read is inside it), so a corrupted count makes the loop run 16.7M times and allocate up to 134 MB per record (callers at lines 4967, 4983, 5210, 5674). Reproduction: write a 62,732-byte R2018 DWG with `DwgWriter` (400 x each of line, circle, arc, text, lwpolyline plus a small block), then overwrite the 4 bytes at offset `0x6E8A` with `FF FF FF FF`. Reading takes about 3 s (optimized build) and 16 s (opt-level 0), against 5 ms for the intact file. Several corrupted records add up. Suggested fix: bound the count by what can fit in the remaining bits (each handle takes at least one byte) and return an error before allocating.

**2. Unchecked `offset += size` in the AC1021 page map**

`src/io/dwg/dwg_reader.rs:2690` (`read_page_map_ac21`): `size` is an `i64` read from the file and is added to `offset` without `checked_add`. With `size = i64::MAX` in the first record, debug builds hit `attempt to add with overflow` (caught by the internal `catch_unwind` and reported as `DWG reader failed: ...`); release builds wrap silently and fail later with an unrelated error (`Section 'AcDb:Classes' not found in file`). Negative sizes are accepted too, and `ind as i32` truncates the page id. Reproduction: write an R2007 DWG, decode the header with `reed_solomon_decode` and `Dwg21CompressedMetadata::from_bytes`, decompress the page map with `decompress_ac21`, set the first record's size to `i64::MAX`, store the map uncompressed (compressed size == uncompressed size) at the end of the file and rewrite the header metadata. Suggested fix: `checked_add` with an `InvalidFormat` error, and reject negative sizes.

**3. Failsafe `DwgReader::read()` returns `Ok(CadDocument::default())` when the file header cannot be read**

In `read_with_stats` (`dwg_reader.rs:1366`, also 1298 for R12) the failsafe branch records an `Error` notification and returns `Ok(ReadOutcome)` with an empty document. `read()` (line 1086) maps that to `Ok(document)` and drops the `ReadStats`, which already knows there is no usable data (`has_usable_drawing_data() == false`). A caller that does not scan `document.notifications` for `NotificationType::Error` cannot tell an unreadable file from an empty drawing. Any valid DWG truncated after its first 256 bytes reproduces it. Suggested fix: make `read()` return `Err` when `!stats.has_usable_drawing_data()` (or document clearly that callers must use `read_with_stats()` in failsafe mode).

**4. Cancellation is only observable at a few progress points**

The only hook is `set_progress_callback(Arc<dyn Fn(u16)>)`, which cannot return a value, so interrupting a read means panicking inside the callback. It is called at phase boundaries and once per record batch in the second pass, but not while decompressing sections, building the object map, or in the loop from (1). With a 560 KB file that decompresses to 32 MB (a single large MTEXT), a cancellation requested 10 ms after progress 50 is only seen at progress 55, after about 85% of the total read time. Suggested fix: an optional cancellation flag in `DwgReadOptions` (for example an `Arc<AtomicBool>`) checked in the decompression and object-map loops and in the per-record loop, returning a dedicated error, or a callback that returns `ControlFlow`.

**Minor (API):** `DimStyle::dimtxsty` (the text style name) is ignored by `DwgWriter` and `DxfWriter`, which write only `dimtxsty_handle`. If only the name is set, the style reads back as `Standard`. Resolving the name through `text_styles` at write time (or returning an error) would avoid the trap.

Environment: acadrust 0.6.9 with `default-features = false`, Rust 1.97, Linux x86_64.
