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

1. **`model.rs`, `pushpull`:** guarda `if !sane(d) { bail!(...) }` no início. Antes, uma distância NaN, infinita ou enorme era aceita e deixava o modelo com números inválidos (achado do teste `puxar_com_valor_ruim_nao_quebra`).
2. **`shapes.rs`, `transform.rs`: entradas não finitas recusadas na fronteira.** `offset` recusa distância inválida; `follow_me` recusa caminho com NaN ou infinito; `transform` (base de mover, girar e escalar) recusa matriz com número inválido; `duplicate` (e `array`, que o usa) recusa deslocamento inválido. Antes, esses números chegavam ao modelo.
3. **`shapes.rs`, busca do ponto mais próximo em `follow_me`:** `partial_cmp(..).unwrap()` virou `total_cmp`, para um NaN não causar pânico.
4. **`loft.rs`, `loft_command`:** refazer um loft já feito (que dependia de receita) retorna erro `changing a loft after it is made is not in this build yet`. A criação de loft segue por `loft_make`; `refresh` e `force` ficaram sem uso nesse caminho.
5. **`components.rs`, `topology.rs`, `transform.rs`:** chamadas a `note_remap` e `follow_recipes` removidas (eram só para âncoras de papel e receitas).
6. **`fix.rs`:** merge de arestas sem o estilo por aresta (`Edge.draft`, retirado com as pranchas).
7. **`vet_face_data`:** continua apagando dados de face ruins, mas sem o aviso (`safety::note_skipped` foi retirado).
8. **Retirada de campos e funções de papel/foto/nuvem/HDRI** em `model.rs` (ver a poda).
9. **`src/lib.rs`, atributo `#![allow(...)]`:** o código podado deixa itens sem uso, importações e variáveis sobrando. O atributo silencia só esses avisos e o clippy, para o CI (`clippy -D warnings`) não barrar a cópia. Nenhum arquivo de `src/` foi reescrito por isso. Quem mudar a cópia deve tirar o atributo e limpar os avisos.
   Junto, `rustfmt.toml` com `disable_all_formatting` (como o openskp) deixa `cargo fmt --check` de fora desta pasta, e o `.github/workflows/ci.yml` exclui `sketchcraft-core` do clippy. Se a cópia for limpa e formatada um dia, tirar as três coisas juntas.

## Dependências

Crates usadas por esta cópia (todas permissivas):

- Já existentes no `Cargo.lock` do projeto: `anyhow`, `glam` 0.30, `serde`, `serde_json`, `earcutr` 0.5.
- **Troca de versão:** `earcutr` 0.5 (o upstream usa 0.4), que já estava no lock do projeto.
- **Novas no lock (precisam de aprovação do Felipe; pedido aberto por card):** `geo` 0.33 e a árvore dela (`geo-types`, `geographiclib-rs`, `i_overlay`, `i_float`, `i_shape`, `i_key_sort`, `i_tree`, `robust`, `rstar`, `spade`, `sif-itree`, `hash32`, `heapless`, `rand_pcg`, `float_next_after`, `earcut`). O `geo` é usado no recorte de faces (`carve_apart`, `poly2d`) em `model.rs` e em `geom.rs`.

## Testes

- **Inline do upstream** (`cargo test -p sketchcraft-core`): 9 testes passam (`deadline`, `model`, `par`).
- **Integração do upstream** `tests/csg_depth.rs` (kernel-only, copiado sem mudança): 1 teste passa.
- **Aprovação, nossos** (`crates/modelo_livre/tests/aprovacao.rs`, 14 testes + 1 `#[ignore]`):
  - solidez e volume de peças típicas, em grupo no modelo (`everything_is_solid` e `solid_info`), com volumes calculados à mão na tabela de cada teste: carcaça, gaveta com cavidade aberta, prateleira cruzando lateral, porta com furo, tampo com cuba, doze peças separadas, peça girada;
  - robustez: entradas inválidas, distância de puxar NaN/infinita/enorme, offset, caminho e escala com NaN, operação sem operandos, prazo do modelo que corta união pesada (com prazo zero a união para com a mensagem de tempo; sem prazo, termina);
  - fuzz determinístico: 120 sequências de até 10 passos (caixas, uniões, subtrações, interseções, giros), semente fixa; checa que nada entra em pânico e que o modelo não fica com número inválido depois de cada passo;
  - desempenho: união de 12 caixas sobrepostas; teste de 3000 caixas `#[ignore]`, rodar com `--release -- --ignored`.

## Lacunas conhecidas (fora dos testes de aprovação desta etapa)

- `round_corner` (arredondar e chanfrar), `thicken` e `loft` estão no núcleo, mas **não têm nenhum teste** (nem de solidez, nem de entrada ruim). `follow_me` e `offset` têm só teste de entrada ruim.
- `transform` confere se a matriz é finita, mas **não confere o resultado**: escalas repetidas podem levar as coordenadas a passar de `MAX_COORD` ou a infinito.
- `rotate_array` com ângulo inválido deixa as cópias já feitas no modelo, porque o upstream desfazia pelo `Engine`, que não foi trazido.
- O upstream protegia o modelo com `check_sane` mais desfazer, dentro do `Engine` (comandos JSON). O `Engine` não foi trazido, então chamadas diretas à API não têm essa rede.
- Os testes de integração do upstream que dependem de comandos (`Engine`) não foram trazidos. O único teste de integração do upstream copiado é `tests/csg_depth.rs`.
- O teste de prazo mostra que uma união é cortada no meio (prazo de 2 ms, parou em cerca de 2 ms), mas a mensagem é a mesma nos dois caminhos (entrada e meio da conta).

## Como atualizar

Qualquer nova cópia do upstream deve partir do commit fixo, refazer a poda e reaplicar os patches acima, e atualizar este arquivo com o novo commit.
