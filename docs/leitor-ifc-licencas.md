# Licenças do leitor_ifc (etapa 0)

Este documento lista as licenças das dependências do `leitor_ifc` e a revisão de origem do código da ifc-lite
(crates `ifc-lite-core` e `ifc-lite-geometry` 33.0.0). Os dados vêm de `cargo metadata --locked` e da leitura dos
arquivos do crate publicado no registry (`~/.cargo/registry/src/*/ifc-lite-*-33.0.0`). Nada foi alterado nas dependências.

## Resumo

- O grafo de dependências normais do `leitor_ifc` tem **77 pacotes de terceiros** (sem contar o próprio crate):
  as duas da ifc-lite (MPL-2.0), a `zip` (já aprovada no workspace, MIT) e **74 transitivas** de licença permissiva.
- Licenças encontradas: MPL-2.0 (ifc-lite-core, ifc-lite-geometry); MIT; Apache-2.0; MIT ou Apache-2.0 (duas licenças,
  escolhe-se uma); Zlib; ISC; BSD (0BSD); CC0-1.0; Unlicense; Unicode-3.0 (`unicode-ident`, junto com MIT/Apache).
- **Nenhuma GPL, LGPL ou AGPL** entra pelo grafo. A busca por esses termos nos fontes da ifc-lite (fora de `generated/`)
  não achou nenhuma ocorrência como licença. O texto de GPL/LGPL/AGPL que aparece em `LICENSE` é o da própria MPL-2.0
  (a definição de "Licença Secundária").
- Os dados de cada pacote estão no `Cargo.toml` do registry. Nenhum pacote do grafo tem campo `license-file`.

## Dependências normais (`cargo tree -p leitor_ifc -e normal`)

| Pacote | Versão | Licença (campo `license` do Cargo.toml) | Entrada |
|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | transitiva |
| approx | 0.5.1 | Apache-2.0 | transitiva |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | transitiva |
| bnum | 0.14.4 | MIT OR Apache-2.0 | transitiva |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | transitiva |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | transitiva |
| constant_time_eq | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 | transitiva |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | transitiva |
| crossbeam-deque | 0.8.8 | MIT OR Apache-2.0 | transitiva |
| crossbeam-epoch | 0.9.21 | MIT OR Apache-2.0 | transitiva |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | transitiva |
| earcutr | 0.5.0 | ISC | transitiva |
| either | 1.19.0 | MIT OR Apache-2.0 | transitiva |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | transitiva |
| fast-float2 | 0.2.4 | MIT OR Apache-2.0 | transitiva |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | transitiva |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | transitiva |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | transitiva |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 | transitiva |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | transitiva |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | transitiva |
| geometry-predicates | 0.3.0 | MIT | transitiva |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | transitiva |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | transitiva |
| i_float | 5.0.0 | MIT | transitiva |
| i_key_sort | 0.12.0 | MIT | transitiva |
| i_overlay | 9.2.1 | MIT OR Apache-2.0 | transitiva |
| i_shape | 5.0.0 | MIT | transitiva |
| i_tree | 0.20.0 | MIT | transitiva |
| ifc-lite-core | 33.0.0 | MPL-2.0 | direta (MPL-2.0) |
| ifc-lite-geometry | 33.0.0 | MPL-2.0 | direta (MPL-2.0) |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | transitiva |
| itertools | 0.14.0 | MIT OR Apache-2.0 | transitiva |
| jpeg-decoder | 0.3.2 | MIT OR Apache-2.0 | transitiva |
| libc | 0.2.191 | MIT OR Apache-2.0 | transitiva |
| libm | 0.2.16 | MIT | transitiva |
| matrixmultiply | 0.3.11 | MIT/Apache-2.0 | transitiva |
| memchr | 2.8.3 | Unlicense OR MIT | transitiva |
| minimal-lexical | 0.2.1 | MIT/Apache-2.0 | transitiva |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | transitiva |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | transitiva |
| nalgebra | 0.35.0 | Apache-2.0 | transitiva |
| nom | 7.1.3 | MIT | transitiva |
| num-bigint | 0.4.8 | MIT OR Apache-2.0 | transitiva |
| num-complex | 0.4.6 | MIT OR Apache-2.0 | transitiva |
| num-integer | 0.1.47 | MIT OR Apache-2.0 | transitiva |
| num-rational | 0.4.2 | MIT OR Apache-2.0 | transitiva |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | transitiva |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT | transitiva |
| png | 0.18.1 | MIT OR Apache-2.0 | transitiva |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | transitiva |
| quote | 1.0.47 | MIT OR Apache-2.0 | transitiva |
| rawpointer | 0.2.1 | MIT/Apache-2.0 | transitiva |
| rayon | 1.12.0 | MIT OR Apache-2.0 | transitiva |
| rayon-core | 1.13.0 | MIT OR Apache-2.0 | transitiva |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | transitiva |
| safe_arch | 1.2.0 | Zlib OR Apache-2.0 OR MIT | transitiva |
| serde | 1.0.229 | MIT OR Apache-2.0 | transitiva |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | transitiva |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | transitiva |
| simba | 0.10.2 | Apache-2.0 | transitiva |
| simd-adler32 | 0.3.10 | MIT | transitiva |
| slab | 0.4.12 | MIT | transitiva |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | transitiva |
| syn | 2.0.119 | MIT OR Apache-2.0 | transitiva |
| syn | 3.0.10 | MIT OR Apache-2.0 | transitiva |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | transitiva |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | transitiva |
| twox-hash | 2.1.5 | MIT | transitiva |
| typed-path | 0.13.0 | MIT OR Apache-2.0 | transitiva |
| typenum | 1.20.1 | MIT OR Apache-2.0 | transitiva |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | transitiva |
| wide | 1.7.1 | Zlib OR Apache-2.0 OR MIT | transitiva |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | transitiva |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT | transitiva |
| zip | 9.9.0 | MIT | direta (workspace) |
| zlib-rs | 0.6.9 | Zlib | transitiva |

Dependências de desenvolvimento (não entram no binário): `chapas`, `ifc`, `modelo` (crates internos do repositório),
`proptest` e `serde_json` (já presentes no workspace por outros crates). `proptest` tem licença MIT ou Apache-2.0.

## Obrigações da MPL-2.0 (ifc-lite-core e ifc-lite-geometry)

A MPL-2.0 é de licença "por arquivo": vale para os arquivos da ifc-lite, não para o restante do programa.

- **Não alteramos nenhum arquivo da ifc-lite.** Usamos os crates publicados em `crates.io`, fixados com `=33.0.0` e
  sem `[patch]` no workspace (conferido em `Cargo.toml`). Se um dia houver patch local, a seção 3.1 (disponibilizar o código
  modificado) passa a valer e deve ser revista.
- **Código-fonte disponível.** Quando o programa for distribuído (binário), os arquivos da MPL precisam continuar disponíveis
  em forma de código-fonte. O crate publicado com o `Cargo.lock` e o endereço do repositório da ifc-lite
  (https://github.com/LTplus-AG/ifc-lite) atendem a isso. A referência deve ir para a documentação de distribuição.
- **Avisos de licença.** Os cabeçalhos e o `LICENSE` dos crates devem ser mantidos. Crédito na tela Sobre é pedido
  pelo briefing na etapa 2 (interface), não nesta etapa.
- **Mistura com código próprio.** O código do programa pode ficar sob outra licença, desde que os arquivos MPL sejam
  mantidos como MPL (seção 3.3 da MPL-2.0). Este projeto não faz isso com os arquivos da ifc-lite.
- **Dependências permissivas (MIT, Apache-2.0, BSD, ISC, Zlib, CC0, Unlicense, Unicode-3.0).** Em distribuição binária,
  exigem reproduzir o aviso de copyright e o texto da licença (MIT, BSD, ISC) e o arquivo NOTICE quando houver (Apache-2.0).
  Isso ainda não foi feito: é pendência da etapa em que o leitor entrar num binário distribuído (ver o relatório).

## Revisão de origem do código da ifc-lite

Procurei nos fontes de `ifc-lite-core-33.0.0` e `ifc-lite-geometry-33.0.0` (excluindo `src/generated/`, o schema gerado do
EXPRESS) as expressões pedidas no briefing: IfcOpenShell, LGPL, GPL, "ported from", "port of", "based on", "copied from",
"adapted from", "derived from", além de Bonsai e referências a projetos de terceiros. Cada ocorrência foi lida no contexto.

### Ports e adaptações encontrados

| Arquivo:linha | O que diz | Conclusão |
|---|---|---|
| `ifc-lite-core/src/guid.rs:83` | "A faithful port of `@ifc-lite/parser`'s `deterministicGlobalId`" | Port do próprio projeto (TypeScript, mesmo repositório LTplus-AG/ifc-lite), sem terceiro. Mesma licença MPL-2.0. |
| `ifc-lite-geometry/src/simplify/mod.rs:10` e `simplify/cluster.rs:7` | "Rust port of the renderer's LOD1 `simplifyIndicesByClustering`" | Port do renderer TypeScript do mesmo projeto. Sem terceiro. |
| `ifc-lite-geometry/src/simplify/boxify.rs:7` | "Port of `buildBoxMeshFromAabb` in `packages/export/src/lod1-generator.ts`" | Port do próprio pacote TypeScript do projeto. Sem terceiro. |
| `ifc-lite-geometry/src/profiles/conic_axis_tests.rs:73` | "Adapted from christof2304/ifc-lite@2cf6747b" | Teste adaptado de um **fork** do mesmo projeto (MPL-2.0). Não há problema de licença identificado, mas a origem é de terceiro (contribuidor). Não conferi o commit citado: não há rede para isso nesta tarefa. Pendência de baixo risco. |
| `ifc-lite-geometry/tests/voids_common/split_wall.rs:3` | "fixture adapted from #10346 for #10512" | Referência a issues internas do projeto. Sem código de terceiro identificado. |

### Comparações (não são cópia de código)

Estas ocorrências citam o IfcOpenShell ou o Bonsai como referência de comportamento, benchmark ou origem de um arquivo de
exemplo. Não há código copiado delas.

- `ifc-lite-core/README.md:283` e `ifc-lite-geometry/README.md:283`: a geometria é "verificada elemento a elemento contra o IfcOpenShell"
  (benchmark público).
- `ifc-lite-core/src/guid.rs:136`: `guid.expand` do IfcOpenShell é mencionado como ferramenta que expande GlobalIds.
- `ifc-lite-core/src/decoder.rs:442` e `ifc-lite-core/src/project_units/scales.rs:66`: comentários sobre o comportamento
  de exportadores (IfcOpenShell, Revit).
- `ifc-lite-geometry/src/profiles/shapes.rs:178`: "IfcOpenShell reference impl" emite a forma de um perfil.
- `ifc-lite-geometry/src/processors/tests.rs:428`: descrição de um arquivo de teste com IfcAdvancedFace.
- Bonsai (BlenderBIM): `ifc-lite-geometry/src/triangulation.rs:28`, `ifc-lite-geometry/src/triangulation_tests.rs:341`,
  `ifc-lite-geometry/src/processors/tessellated/indices_tests.rs:280` e outros. São menções a arquivos exportados por esse
  programa.

### Fixtures de teste (34 arquivos `.ifc`)

Há 34 arquivos `.ifc` em `tests/fixtures/` dos crates da ifc-lite. Eles são lidos pelos testes da própria ifc-lite
através de `ifc_lite_testkit::fixture_text`, que não entra no grafo do `leitor_ifc`. O `leitor_ifc` **não usa esses
arquivos** e nenhum deles entra no nosso binário. Alguns testes citam caminhos como `ifcopenshell/advanced_brep.ifc`
(`ifc-lite-geometry/src/processors/tests.rs:37`), que parecem vir de um conjunto de modelos do IfcOpenShell. A licença de
cada fixture **não foi verificada** (pendência, sem efeito no binário).

### Resultado

- Nenhum trecho copiado de GPL, LGPL ou IfcOpenShell (código) foi encontrado.
- Os ports são do próprio projeto ifc-lite; o único código de terceiro identificado é a adaptação de um fork (`christof2304`),
  no mesmo projeto e sob MPL-2.0.
- As fixtures não entram no binário do leitor. A licença delas fica como pendência.
