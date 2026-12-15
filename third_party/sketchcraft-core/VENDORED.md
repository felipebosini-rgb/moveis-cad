# SketchCraft: núcleo de modelagem podado (cópia fixa)

Esta pasta é uma **cópia podada** do núcleo de modelagem do SketchCraft, usada como base do modelador livre
do Axiordos Arq (etapa 0: teste de aprovação). Não é o programa inteiro.

- **Origem:** https://github.com/jasonsutter87/sketchcraft
- **Commit fixo:** `93a7114` (Merge PR #737, versão 0.3.19, 13/12/2026)
- **Licença:** MIT, © Jason Sutter. O texto completo está em `LICENSE` (cópia do arquivo da raiz do upstream).
- **Decisão:** Felipe Baptista aprovou por card, em 2026-12-15 00:41 UTC, o teste de aprovação da etapa 0.
  Fora desta cópia: a etapa 1 (objeto "Modelo livre" na tela), que depende da aprovação desta.

## O que entrou

Módulos do núcleo (`src/`), todos do commit `93a7114`, com a poda e os patches listados abaixo:

| Módulo | Papel |
|---|---|
| `model.rs` | modelo, faces, arestas, vértices, grupos, instâncias; puxar (`pushpull`), desfazer de limites |
| `geom.rs` | geometria: normais, base 2D, área, triangulação |
| `shapes.rs` | formas: círculo, toro, offset, `follow_me`, alinhar perfil |
| `csg.rs` | booleanas (união, subtração, interseção) por BSP, volume, prismas |
| `roundcorner.rs` | arredondar e chanfrar arestas |
| `thicken.rs` | espessura de face e puxar em conjunto |
| `loft.rs` | loft entre perfis (só criação; refazer loft já feito foi retirado) |
| `intersect.rs` | interseção e espelho (`flip`) |
| `topology.rs` | divisão de aresta, desenho de linha, ponto de aresta |
| `makefaces.rs` | criar faces a partir de linhas |
| `fix.rs` | verificação de sólido (`is_solid`, `everything_is_solid`) e conserto |
| `components.rs`, `dynamic.rs`, `builders.rs`, `transform.rs`, `nesting.rs`, `subd.rs` | dependências do núcleo: componentes, mover/escalar/girar, limite de aninhamento, subdivisão |
| `mesh.rs`, `edges.rs`, `par.rs`, `text.rs`, `clock.rs`, `deadline.rs` | malha, arestas, paralelismo, texto, relógio e prazo de operação |

`lib.rs` lista só esses módulos. O crate compila sem o programa inteiro.

## O que saiu (poda)

Conforme a decisão aprovada, e o que mais ficou de fora porque o núcleo não precisa dele:

- **Animação:** `anim`, `animate`, `animrender`, `timeline`, `flipbook`. Campos `anim` e `timeline` do modelo saíram.
- **Nuvem de pontos:** `cloud`. Campo `clouds` saiu.
- **HDRI:** `hdri`, tipo `Hdri` e campo `hdri`.
- **Pranchas (desenho em papel):** `drafting`, `draft/`, `callouts`, `layout`, `anchors`. Saíram `sheets`, `sheet_items`, `title_blocks`, `drafting`, o estilo de linha por aresta (`Edge.draft`, `EdgeDraft`), e as âncoras de cota (`Annotation::Dimension.anchors`, `is_attached`, `remaps`).
- **Fotos:** `photomodel`, `photoproject`, `matchphoto`. Saíram `photo_points`, `photo_edges`, `photo_guides` e `View.photo`.
- **Receitas e corte:** `recipe`, `cutplan`. Saíram `Group.recipe` e `cut_stock`. O loft não guarda mais receita: refazer um loft já feito retorna erro nesta cópia.
- **Segurança de imagem:** `safety` (checagem de dimensões de imagem por decodificação, com a crate `image`). Saíram `vet_pictures`, `drop_oversize_pictures*` e a checagem de imagens grandes. A checagem de entrada de imagens fica na camada de importação do Axiordos.
- **Rede:** `plugnet`, `cloud`, `http`, `mcp`, `webexport`. Nada de rede foi trazido.
- **Comandos e I/O:** `commands`, `library`, `policy`, `live`, `scene`, `render`, `export*`, `import`, `skp*`, `fbx*`, `dxf`, `dwg`, `ifc*`, `blender`, `texmap`, `texpaint`, `pt`, `plugins`, `format`, `environment`, `history`, `backups`, `warehouse`, `print`, `sandbox` etc. Os testes de integração do upstream que dependem de `Engine` (comandos JSON) não foram copiados.

## Patches (registrados)

Qualquer mudança além da poda está listada aqui:

1. **`model.rs`, `pushpull`:** guarda `if !sane(d) { bail!(...) }` no início. Antes, uma distância NaN, infinita ou enorme era aceita e deixava o modelo com números inválidos (achado do teste `puxar_com_valor_ruim_nao_quebra`). Esse é o único patch de comportamento.
2. **`loft.rs`, `loft_command`:** refazer um loft existente (que dependia de receita) retorna erro "não está nesta versão ainda". A criação de loft segue igual (`loft_make`).
3. **`components.rs`, `topology.rs`, `transform.rs`, `model.rs`:** chamadas a `note_remap` e `follow_recipes` removidas (eram só para âncoras de papel e receitas).
4. **Retirada de campos e funções de papel/foto/nuvem/HDRI** em `model.rs` (ver a poda). Não há outra mudança de lógica.

## Dependências

Crates usadas por esta cópia (todas permissivas):

- Já existentes no `Cargo.lock` do projeto: `anyhow`, `glam` 0.30, `serde`, `serde_json`, `earcutr` 0.5.
- **Novas no lock (precisam de aprovação do Felipe):** `geo` 0.33 e a árvore dela (`geo-types`, `geographiclib-rs`, `i_overlay`, `i_float`, `i_shape`, `i_key_sort`, `i_tree`, `robust`, `rstar`, `spade`, `sif-itree`, `hash32`, `heapless`, `rand_pcg`, `float_next_after`, `earcut`). O `geo` é usado no recorte de faces (`carve_apart`, `poly2d`) em `model.rs` e em `geom.rs`.

## Testes

- **Inline do upstream** (`cargo test -p sketchcraft-core`): 9 testes passam (`deadline`, `model`, `par`).
- **Integração do upstream** `tests/csg_depth.rs` (kernel-only, copiado sem mudança): 1 teste passa.
- **Aprovação, nossos** (`crates/modelo_livre/tests/aprovacao.rs`):
  - solidez e volumes de peças típicas de móvel (painel lateral, carcaça, gaveta, prateleira, porta com furo, tampo com cuba, edifício de 12 peças);
  - robustez (entradas inválidas, NaN, face inexistente, operação sem operandos, prazo do modelo);
  - fuzz determinístico (200 sequências, semente fixa, sem pânico);
  - desempenho (união de 20 peças; fuzz longo marcado `#[ignore]`).
  - Release: `cargo test -p modelo_livre --release -- --include-ignored` passa (39 s no total, incluindo compilação).

## Como atualizar

Qualquer nova cópia do upstream deve partir do commit fixo, refazer a poda e reaplicar os patches acima, e atualizar este arquivo com o novo commit.
