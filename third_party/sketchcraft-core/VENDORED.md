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
| `pt.rs` (só a BVH), `draft/` (`hidden`, `ir`, e `cache` só com o `World`) | linhas ocultas do corte 3D (seção própria, mais abaixo) |
| `section.rs` (só o corte em laços; sem `drafting`) | tampa do corte 3D: laços fechados com furos por dono, para a hachura sólida (seção própria, mais abaixo) |

`lib.rs` lista só esses módulos. O crate compila sem o programa inteiro.

## O que saiu (poda)

Conforme a decisão aprovada, e o que mais ficou de fora porque o núcleo não precisa dele:

- **Animação:** `anim`, `animate`, `animrender`, `timeline`, `flipbook`. Campos `anim` e `timeline` do modelo saíram.
- **Nuvem de pontos:** `cloud`. Campo `clouds` saiu.
- **HDRI:** `hdri`, tipo `Hdri` e campo `hdri`.
- **Pranchas (desenho em papel):** `drafting`, `draft/` (exceto o que o corte 3D usa, ver a seção própria), `callouts`, `layout`, `anchors`. Saíram `sheets`, `sheet_items`, `title_blocks`, `drafting`, o estilo de linha por aresta (`Edge.draft`, `EdgeDraft`), e as âncoras de cota (`Annotation::Dimension.anchors`, `is_attached`, `remaps`).
- **Fotos:** `photomodel`, `photoproject`, `matchphoto`. Saíram `photo_points`, `photo_edges`, `photo_guides` e `View.photo`.
- **Receitas e corte:** `recipe`, `cutplan`. Saíram `Group.recipe` e `cut_stock`. O loft não guarda mais receita: refazer um loft já feito retorna erro nesta cópia.
- **Segurança de imagem:** `safety` (checagem de dimensões de imagem por decodificação, com a crate `image`). Saíram `vet_pictures`, `drop_oversize_pictures*` e a checagem de imagens grandes. A checagem de entrada de imagens fica na camada de importação do Axiordos.
- **Rede:** `plugnet`, `cloud`, `http`, `mcp`, `webexport`. Nada de rede foi trazido.
- **Comandos e I/O:** `commands`, `library`, `policy`, `live`, `scene`, `render`, `export*`, `import`, `skp*`, `fbx*`, `dxf`, `dwg`, `ifc*`, `blender`, `texmap`, `texpaint`, `plugins`, `format`, `environment`, `history`, `backups`, `warehouse`, `print`, `sandbox` etc. Os testes de integração do upstream que dependem de `Engine` (comandos JSON) não foram copiados.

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

Fechadas na etapa 1A (testes em `crates/modelo_livre/tests/lacunas.rs`, `seguro.rs` e `correcoes.rs`, todos pela porta
`ModeloLivre::operar` ou `operar_mantendo_solido`, que fazem o papel do `Engine` do upstream: checagens, desfazer e prazo):

- `round_corner` (chanfro e arco com n trechos), `thicken`, `joint_push_pull` e `loft`: volume conferido com conta à mão
  e entradas ruins (NaN, zero, enorme, perfil inválido).
- `transform`/`scale`: volume conferido; escala repetida para no último estado bom; espelho mantém sólido e volume; escala
  que achata é recusada pelo núcleo (patch 18); escala que deixa faces abaixo de 10 µm é recusada pela porta (`FaceEstreita`).
- `rotate_array` com ângulo NaN ou infinito: a porta desfaz as cópias já feitas.
- Componentes: expansão acima de 2 milhões de cópias é recusada antes da caixa envolvente (`ExpansaoGrande`); ciclo mesmo
  sem colocação (`PecaDentroDeSi`); aninhamento acima de 64 níveis (`AninhamentoDemais`); cópias dinâmicas conferidas; a
  coordenada é a da definição que o núcleo desenha (a da raiz primeiro).
- Sólido: Puxar, Mover, Girar e Escala (`operar_mantendo_solido`) recusam sólido que abre (`SolidoAberto`) e casca que
  fica do avesso (`SolidoAvesso`). Borracha, Grupo e Pintar (`operar`) podem abrir sólido (decisão do coordenador).
- Contador de ids conferido em todos os níveis (`verificar`) e subido na abertura (`repair_ids`).
- Abertura (`de_model`) e porta: uma limpeza antes de `verificar` (canto repetido em seguida e espora `a, b, a`
  saem da face, furo sem área sai, face com menos de três cantos sai, e a aresta que falta entre dois pontos seguidos de
  uma face é criada). Na porta de sólido, a limpeza roda também antes da checagem de sólido. Não muda a área nem a forma
  das faces que ficam (o que sai tem área zero), mas muda as arestas que cada face usa: uma parede que usava a borda de
  um furo sem área fica aberta. A porta de sólido recusa esse caso (`SolidoAberto`); a abertura só avisa. Na abertura,
  também: repara ids, prazo sobrando, grupo em edição
  inexistente, ligações a grupo ou pai que não existe, grupo dentro de si (o pai sai), aresta `a == b`, face com
  referência quebrada, sem área ou com canto repetido fora de seguida, colocação com matriz que não é afim, singular ou
  sem escala (a peça sai), material que não existe (a face fica sem material), subdivisão e classe que apontam para o
  que não existe. Coordenada fora de ±1000 m e face estreita antiga são só aviso (nada é movido). Id repetido e
  coordenada acima de 1e9 continuam recusados.
- Rede do `check_sane` e do desfazer: a porta faz as duas coisas, mais o pânico e o prazo (um `Duration` maior que um dia
  é limitado a um dia).

Ainda abertas:

- `round_corner` com raio maior que a peça: **decisão, não pendência** (correções do PR 1A, item 11). O núcleo reduz o raio
  ao que as faces ao lado da aresta aceitam e avisa (`RoundReport.clamped`). A porta aceita, e o teste fixa o raio em 0,392 m.
- `solid_info` devolve `None` para peça com espessura abaixo de uns 5 µm. Causa (esta nota corrige a anterior, que supunha
  a soldagem de 1e-6 m): `csg::key`, usado por `inspect_edges`, arredonda a 10 µm (1e5 por metro); abaixo disso as duas
  camadas de uma chapa caem no mesmo ponto e cada aresta conta quatro usos. O núcleo não foi mudado. A porta não deixa criar
  face com largura abaixo de 10 µm (`LARGURA_MINIMA_M`), então o caso não chega ao modelo livre.
- `fold` dentro de `transform` ainda apaga as faces que colapsam quando a matriz não é singular (a porta não gera esse caso
  hoje). A matriz singular agora é recusada (patch 18).
- `follow_me` e `offset`: só têm teste de entrada ruim (`aprovacao.rs`), sem teste de volume ou de solidez.
- Os testes de integração do upstream que dependem de comandos (`Engine`) não foram trazidos.
- As mensagens do núcleo continuam em inglês; a porta as guarda como detalhe (`Operacao`, `Interno`).
- O teste de prazo mostra que uma união é cortada no meio, mas a mensagem é a mesma nos dois caminhos (entrada e meio da conta).
- No wasm32 o prazo é ignorado (`seguro.rs`, documentação do módulo): o corte é por pânico, que aborta lá. Tem de ser
  resolvido antes da tela do iPad.
- `broken_refs(true)` exige arestas para cada lado das faces: uma face sem aresta é recusada como referência quebrada na
  porta, e a abertura cria a aresta que falta (ou a porta, na limpeza). Testes em `crates/modelo_livre/tests/segunda_rodada.rs`.
- Tolerância: largura, coordenada e "não piorar" usam 1e-6 relativo. Uma peça de chapa fina antiga (abaixo de 10 µm, que o
  arquivo já tinha) abre com aviso e pode ser movida e girada; mas copiar essa peça continua recusado, porque a cópia
  cria faces novas abaixo do mínimo. Afrouxar isso pede comparação face a face (decisão em aberto).
- **Lacuna aberta N5 (ferramenta Puxar, 2C):** a porta confere o volume total da casca. Se só uma parte da peça vira
  do avesso, o total continua positivo e passa. Caso mínimo: peça em L (0,6 x 0,4 m, base de 0,3 m, parte alta até 0,72
  m), topo empurrado -0,9 m: `operar_mantendo_solido` dá `Ok` e `solid_check` diz sólido, com volume de uma peça que não
  existe. A ferramenta Puxar tem de limitar a distância à face oposta mais próxima cuja projeção se sobreponha à da
  face puxada (o `far_face` do núcleo acha o topo, mas não a base do L). Teste que fixa o comportamento de hoje:
  `lacuna_n5_puxar_alem_do_piso_da_peca_em_l_passa_hoje` (`segunda_rodada.rs`).
- **Lacuna aberta N6 (ferramenta Booleana, defeito do núcleo, anterior a este PR):** subtrair um bloco fino que entra
  0,1 mm num painel (bloco de 6 x 420 x 50 mm, painel de 0,6 x 0,4 x 0,018 m) do painel devolve `Ok` com aresta aberta,
  nas duas portas (`operar` e `operar_mantendo_solido`). Com a ordem contrária o resultado fecha. Causa provável, por
  leitura e não confirmada: `csg::key`/`to_group` agrupa planos com passo de 0,1 mm (`q = x * 1e4`). A ferramenta
  Booleana tem de rodar `solid_check` no grupo do resultado e recusar se os operandos eram fechados e ele não é. Teste
  que fixa o comportamento de hoje: `lacuna_n6_subtrair_bloco_fino_de_painel_abre_sem_erro_hoje` (`segunda_rodada.rs`).
- Nas faces de componentes que não estão colocados em lugar nenhum, a largura não é conferida (o usuário não as vê); ela
  é conferida quando a peça é colocada, e a colocação que traz face estreita é recusada.
- **Lacuna aberta, custo quadrático das cascas do avesso (terceira revisão do PR 1A):** muitas cascas fechadas do avesso
  no MESMO grupo (ou soltas) deixam a conferência quadrática. Medido em release (4 núcleos): 400 caixas, 1,1 s; 1.600
  caixas (41.600 entidades), 27 s num Puxar, sem prazo por padrão. Não é regressão: a rodada anterior (11bb312) dava
  1,24 s com 400. O caso com um grupo por caixa está resolvido (1.600 em 95 ms). Causa, por leitura e não confirmada: a
  `shell_nested` deste núcleo (`src/fix.rs`, linha 318), chamada para cada casca do avesso. Enquanto não for trocada,
  operação sobre arquivo importado deve rodar com prazo (`operar` e `operar_mantendo_solido` aceitam `Some(Duration)`).

## Corte 3D: linhas ocultas (PR 1, `crates/vista_corte`)

Entrou para gerar a vista 2D do corte 3D (decisão do Felipe, cards de 2026-12-16): o `draft/hidden.rs` do upstream
(cópia quase integral), a BVH do `pt.rs` e o que o `hidden` usa de `draft/ir.rs` e `draft/cache.rs`. O algoritmo não
foi reescrito. Origem: os mesmos arquivos do commit fixo `93a7114` (`core/src/pt.rs` e `core/src/draft/{hidden,ir,cache,mod}.rs`).

| Arquivo | Upstream (linhas) | Cópia (linhas) | Conteúdo |
|---|---|---|---|
| `draft/hidden.rs` | 386 | 385 | integral; 3 linhas mudadas (patches 11) |
| `pt.rs` | 1148 | 257 | 247 linhas da BVH sem mudança, 5 retiradas (patch 13), cabeçalho novo |
| `draft/ir.rs` | 690 | 230 | 167 linhas sem mudança; o resto é cabeçalho e os tipos de `Pens` e `Prim` com a poda (patch 12) |
| `draft/cache.rs` | 516 | 52 | 36 linhas do `World` sem mudança, mais o construtor `pronto` (patch 10) |
| `draft/mod.rs` | 23 | 7 | só `cache`, `hidden` e `ir` |

Os comentários de código do upstream ficam em inglês, sem tradução (é cópia). Os comentários novos (cabeçalhos e o
adaptador `crates/vista_corte`) estão em português.

**Patches** (a numeração continua a da lista acima):

10. `draft/cache.rs`: `World::pronto(tris, edges)` preenche os triângulos e as arestas do mundo sem um `Model` do
    SketchCraft. Sem isso não há entrada pronta, porque os campos do `World` são privados. A cena do Axiordos não vira
    `Model`, para não juntar as faces de chapas encostadas (a geometria "grudenta"). Saíram também o bloco
    `// ---- hatches` e o doc órfão "Generated hatches..." (eram do `HatchCache`, que saiu; sobravam como doc do
    `impl World` do patch).
11. `draft/hidden.rs`: (a) sai `let styles = &self.m.drafting;` (o `Model` desta cópia não tem `drafting`); (b) as duas
    chamadas `self.pens.for_tag(styles, we.tag, we.draft, ...)` viram `base_ink.clone()` e `base_ghost.clone()` (o
    `WEdge` desta cópia não tem `draft`, e o estilo por tag saiu). Nada mais mudou no algoritmo.
12. `draft/ir.rs`, poda: `Pens` sem `hatches`, `section`, `for_cut`, `for_tag` e `parse_hex` (o estilo por tag e por
    aresta saiu com o `drafting`); `Prim` sem `Image` e `Hatch` (puxam a crate `image` e o módulo `hatch`); saem `Page`,
    `Doc`, `Cv`, `cull`, `pack`, `expanded`, os métodos de `Lines`, `PT` e `NO_EDGE`, que o `hidden` não usa.
    Também saíram: `Pens::with_faces` e o `impl PartialEq for Prim` (o `Prim` deixou de ser comparável; nada desta
    cópia depende disso). O doc de `Pens` foi trocado por um em português ("A tabela de canetas padrão...") e não
    é mais o do upstream; o cabeçalho do arquivo diz "comentários do upstream, sem mudança", o que não vale para esse doc.
13. `pt.rs`: a função `hit` (vizinho mais próximo, só do path tracer) saiu. `Aabb::hit` e `hit_from` ficam, porque
    `blocked` usa.
14. `src/lib.rs`: `pub mod draft;` e `pub mod pt;`.

**Dependências:** nenhuma crate nova. O `Cargo.toml` desta cópia não mudou; no `Cargo.lock` entrou só o pacote do
crate `vista_corte`.

**Adaptador** (`crates/vista_corte`, sem GPU; não depende do `vista3d`, que puxa wgpu, obvhs e image):
- Entrada: `MalhaCorte` (posições, triângulos e arestas, em mm) e `Plano` (mm, mesmo critério do `PlanoDeCorte` da
  vista 3D: fica o lado da normal). A conversão da `CenaVista` fica no app (PR 2).
- Unidades: o `hidden` trabalha em metros (÷ 1000). `k = 1000 / E` mm de papel por metro, com `E` inteiro de 1 a 1000
  (`ESCALA_MAXIMA`; fora disso, `EscalaInvalida`). A resolução (0,05 mm) e a amostra (0,5 mm) valem no papel da escala.
- **Âncora (correção da revisão do PR 145):** o centro da caixa dos pontos do lado que fica, em metros, com
  `c = [âncora·direita·k, −âncora·cima·k]`. A coordenada do papel é a mesma da origem; a diferença é só a precisão do
  `hidden` (f32 relativo à âncora). Com a âncora na origem, a 5 km ou em UTM (~7,4e9 mm) as ocultas saíam visíveis.
  Coberto por `placa_na_frente_continua_tapando_longe_da_origem`. Saída: `x_mm = x_papel · E` e `y_mm = −y_papel · E`.
- **Retângulo de visão:** só o que fica do plano (vértices do lado que fica e os cruzamentos das arestas com o plano).
- Erros do `hidden`: `deadline::poll` sai por unwind e um operário pode falhar. O adaptador põe `catch_unwind` em volta
  de `View::lines()`: prazo estourado (`deadline::is_exceeded`, ou erro com o prazo já passado) vira `Cancelado`; o
  resto vira `Falha` com mensagem em português. O prazo é o de quem chama (`deadline::scope`); o app (PR 2) define o dele.
- **Quadro da saída (`oculta.rs`, `Quadro`, R6):** no horizontal (planta), as coordenadas do projeto (sem deslocamento).
  No corte vertical por dois pontos, como `cad2d::vistas::gerar_corte`: a horizontal conta do `a` (lado esquerdo) ou do
  `b` (lado direito, olhando para trás), e a vertical do piso (`OpcoesCorte::piso_mm`, padrão 0). Sem espelhamento e sem
  x negativo no lado direito. A conta é só a subtração do deslocamento sobre a coordenada absoluta do `hidden`.
- Contorno cortado (`contorno.rs`): interseção do plano com os triângulos, no mesmo quadro. Tolerância de 1e-6 mm: um
  vértice a até isso do plano está no plano; o triângulo só corta com vértices **estritamente** dos dois lados; segmento
  de comprimento menor que isso é descartado. Antes, o vértice no plano contava como "fica", e um aéreo apoiado em 1500
  mm saía cortado.
- Emenda (`emenda.rs`): tira as duplicatas exatas e junta os colineares que se tocam ou se sobrepõem, nas três camadas.
  Compara extremos numa grade de 1 µm, com conta em inteiros de 128 bits. Teste de propriedade: o comprimento que sai é
  o da união.
- Teto de entidades: `max_entidades` (padrão: `LimitesDaVista::default().max_entidades` do cad2d, 300 mil). Passando
  dele, sai parcial com aviso `LimiteDeEntidades`. Ordem: cortado, visíveis, ocultas.
- Camadas: `CORTE-VISTA`, `CORTE-OCULTA` (tracejada, `DASHED`) e `CORTE-CORTADO` (0,5 mm). A vista sai como `cad2d::vistas::Vista`, com o nome "Corte 3D (data/hora)".

**Testes** (`crates/vista_corte/tests/corte.rs` e os unitários de `contorno.rs` e `emenda.rs`, sem `#[ignore]`, exceto o
de desempenho): duas caixas (arestas de trás somem no trecho tapado); plano cortando caixa (contorno retangular exato,
nada do lado descartado); `cover` ligado e desligado (desenho igual, 1e-9); cena vazia, plano sem nada e malha com NaN;
ocultas tracejadas com `beyond`; placa na frente de carcaça a 0, 5 km e em UTM (2720 mm, só a porta); aéreo apoiado em
1500 não gera cortado; vértice no plano não gera traço nulo; prazo zerado vira `Cancelado` nos caminhos sequencial e
paralelo; escala fora de 1..1000 dá erro; teto de entidades corta e avisa; planta com x e y do projeto; vertical por dois
pontos dos dois lados (o lado direito sai com x de 200 a 800, contado do `b`); o mesmo corte 5 km longe da origem;
piso de 1000 mm (z de 0 a 600); piso infinito dá erro; caminho
paralelo com 2400 arestas. O de desempenho (`#[ignore]`) roda em release. Nos cinco arquivos do upstream não há testes
inline (`#[cfg(test)]`), então não há o que trazer. O upstream testa o cover em `tests/`, que não foi copiado.

**Desempenho medido:** cozinha de 200 peças (balcão e aéreo), 1:50, com ocultas, release: 0,015 s (320 linhas, depois da
emenda; o relatório do revisor mediu 1600 antes da emenda, com 0,016 s). Limite do roteiro: 2 s.

**Riscos herdados do upstream (não corrigidos nesta cópia; PR 145, revisão, R9):**
- **Pilha fixa de 64 na BVH** (`pt.rs`, `stack = [0u32; 64]`): quando a pilha enche, `if sp + 2 > stack.len() { continue }`
  pula nós **em silêncio** (o desenho perde trechos sem erro). Profundidade medida pelo revisor: 27 (1 milhão de
  triângulos numa torneira mais um prédio de 100 m) e 34 (30 escalas geométricas). Abaixo de 64 o risco é baixo, mas não
  é zero.
- **Pânico duplo no `thread::scope`** (`draft/hidden.rs`, `edge_lines`): o `?` no primeiro `join` com erro deixa os
  outros handles sem `join`; se **dois** operários entrarem em pânico, o `std::thread::scope` entra em pânico ao fechar.
  O adaptador pega esse pânico no `catch_unwind` e devolve `Falha`, mas o defeito está no upstream.
- **Mensagens em inglês** do `hidden` (operário parado, prazo). O adaptador não as repassa: usa mensagens fixas em
  português (`MSG_OPERARIO`, `MSG_INTERNO`).

**Lacunas:** o `World` não calcula as faces (não são usadas). As entidades da vista saem com `Id` aleatório
(`Entidade2D::nova`), porque a vista não é regerada nesta etapa. O cancelamento (`Cancelado`) só acontece quando quem chama
define um prazo com `deadline::scope`; o app (PR 2) precisa ligar isso ao botão Cancelar (o prazo do upstream é por
thread, então a tela não cancela "já" por fora). Decisões do PR 2:
- **R6 (feito):** quadro do corte vertical alinhado ao do `cad2d::vistas::vertical` (ver "Quadro da saída").
- **R2 (não feito, documentado):** tampa ou hachura do interior cortado. O contorno sai em segmentos por triângulo, sem
  laços; encadear e pôr hachura sólida por cima das linhas passa do ajuste pequeno, e falta confirmar no montador do
  `cad2d` que a hachura tapa as linhas de trás. Registrado no módulo `lib.rs`.
- **Cancelar (feito, sem interromper a thread):** o app solta o `Calculo` e descarta o resultado. O prazo do upstream é
  por thread, então não dá para parar o cálculo por fora: a thread termina sozinha (1 a 2 s em cena grande).
- **Licença e crédito (feitos):** `LICENSE-SketchCraft.txt` é exigido no pacote do programa (`empacotar.rs`, junto com o
  da OpenSKP) e copiado pelo workflow de release; a tela Sobre credita o SketchCraft (MIT, Jason Sutter).

## Tampa do corte (`section.rs`, PR 2 do corte 3D)

Entrou para pintar o interior cortado do corte 3D (R2 do PR 145), decisão do Felipe em 2026-12-17 (card "Copiar já,
PR pequeno"). Origem: `core/src/section.rs` do commit fixo `93a7114` (390 linhas, MIT, Jason Sutter), copiado com a
poda abaixo.

- **Usado por:** `crates/vista_corte/src/tampa.rs`, que chama `Model::default().section_of(faces, origem, normal)` e
  pega `Cut::regions` (contorno de fora e furos de cada dono). Cada região vira uma hachura sólida no desenho.
- **Poda:** saíram `Model::section` e `Model::section_styled` (usam `world_faces` e `drafting`), a resolução de
  prioridades por tag (`resolve_priorities`, `priorities_in_use`, `priority_of`, `SLIVER_AREA`), que usa `geo` e
  `drafting::Drafting`. `Cut::svg` e `Cut::dxf` ficaram (não dependem da poda). `Region.tag` ficou (vem de `WFace.tag`).
- **Patch 15 (`section.rs`, `section_of`):** a assinatura perdeu o parâmetro `drafting`, e o corte das regiões não passa
  mais por prioridades de tag (sem `drafting`, todas as regiões saem como no encadeamento). O corpo do encadeamento e
  o aninhamento (contorno ou furo pela profundidade, por dono) estão como no upstream.
- **Sem dependência nova:** `geo` e a árvore dela já estavam no lock (vêm do `model.rs`); nenhum pacote entrou.
- **Ajuste do adaptador (fora da cópia):** o dono de cada triângulo é a componente ligada por vértice compartilhado
  (uma peça na cena). Peça que só encosta no plano (sem vértice dos dois lados) não gera tampa. O cálculo roda em torno
  do centro da caixa da cena (como o `hidden`), para coordenadas grandes (UTM) não perderem a precisão.
- **Unidades:** o `tampa.rs` passa mm ao `section`, e não metros como no upstream. As tolerâncias dele (chave de 1e-6,
  `ON` de 1e-9, área mínima de 1e-10) ficam em mm, o que é mais fino que no upstream. Medido pelo revisor (PR 2 do
  corte): 5683 peças com rotação e inclinação aleatórias, cortes horizontais e verticais, origem, 5e5 e 7,4e6 mm, sem
  tampa perdida. Decisão registrada aqui; se a cópia mudar, voltar a metros (÷ 1000, como o `oculta.rs`).
- **Limite conhecido (encadeamento por vértice):** o dono é a componente de vértices. Dentro de um dono, o encadeamento
  pega, num vértice com mais de dois segmentos, o primeiro segmento livre. Com a malha de cada peça em blocos contínuos
  (como a cena e as peças geradas) não há falha. Com os triângulos embaralhados e peças que se tocam só na quina ou
  numa face, o revisor mediu perda de área em parte dos casos (e laço em "8" descartado), e um sólido dentro de outro no
  mesmo dono vira furo. O efeito é a tampa sumir ou sair menor, sem aviso. Correção prevista: ligar os triângulos por
  aresta de exatamente dois triângulos (não por vértice) e testar com malhas com vértice em T.
- **Prazo e pânico:** o `section_of` não consulta o prazo (não há `deadline::poll` nele). O `tampa.rs` roda dentro de
  `catch_unwind` (pânico vira `Falha`, prazo estourado vira `Cancelado`) e o prazo é conferido logo depois. Num dono só
  com N laços o custo é quadrático (medido: 2000 laços num dono 151 ms; 10000 laços, 2,7 s); peças separadas são
  lineares (10000 laços, 246 ms).
- **Traços sob a tampa:** os traços visíveis e ocultos que caem dentro de uma tampa saem do desenho (`lib.rs`,
  `tirar_o_que_esta_sob_as_tampas`, com `geo::BooleanOps::clip`). Sem isso a tela, que pinta o preenchimento antes dos
  traços, mostraria as linhas de trás por cima da tampa. A `geo` já estava no lock (vem do `model.rs`); a `vista_corte` só
  passou a declarar a dependência direta, mesma versão.
- **Colineares:** os pontos no meio de trechos retos saem da tampa (`sem_colineares`), para não pesar no arquivo.
- **Testes:** `crates/vista_corte/tests/tampa.rs` (12): caixa, tubo com furo, peça só encostada, plano longe, peças
  separadas que se sobrepõem (uma tampa cada), móvel típico (3 de 4 peças cortadas), caixa girada na origem e em UTM, ordem de desenho
  (ocultas, visíveis, tampa, cortado), traço de trás sob a tampa some (com mutante confirmado: sem o recorte o teste
  falha), teto que guarda o contorno antes da tampa, e ida e volta pelo DXF (HATCH lido de volta).

## Patches da etapa 1A (modelo livre seguro)

16. **`csg.rs`, `to_group` (vizinhança da grade de soldagem):** `c.0 + dx`, `c.1 + dy` e `c.2 + dz` viraram
    `saturating_add`. Um ponto de coordenada enorme (1e300 m) põe a célula em `i64::MAX`, e somar 1 estourava (pânico
    em depuração; em release dava a volta em silêncio). Agora a operação termina e a porta recusa a coordenada
    (`ForaDoLimite`). Teste: `ponto_enorme_no_to_group_da_erro_de_limite_e_nao_panico` (`crates/modelo_livre/tests/lacunas.rs`).

17. **`subd.rs`, vizinhança da grade de soldagem (linha ~224):** `c.0 + dx`, `c.1 + dy` e `c.2 + dz` viraram
    `saturating_add`, como no patch 16 (mesma causa: célula de ponto enorme em `i64::MAX`). A porta não chega a essa
    função hoje (o modelo livre ainda não tem `cages`), e não há teste direto dela: o que se prova é que a porta recusa
    o ponto enorme antes (`ForaDoLimite`, teste `ponto_enorme_no_to_group_da_erro_de_limite_e_nao_panico`).
18. **`transform.rs`, matriz singular:** `transform` recusa a matriz cujo determinante, em valor absoluto, não passa de
    `1e-12` vezes o cubo da maior coluna (critério relativo: uma escala pequena e legítima, como 1e-9 em um eixo, passa;
    fator zero, que achata, não). Mensagem: "the move, turn or scale would flatten the geometry to zero thickness (a
    singular matrix), so it was not done". Antes, `fold` apagava em silêncio as faces colapsadas. Teste: `face_solta_achatada_e_recusada`
    e `escala_que_achata_e_recusada` (`crates/modelo_livre/tests/`).
19. **`model.rs`, `max_own_id`:** de `fn` privada para `pub fn`, para a checagem do contador de ids do modelo livre
    (`verificar`, em cada nível). Teste: `contador_de_ids_baixo_e_recusado_pela_porta` e `contador_de_ids_baixo_num_componente_e_recusado_pela_verificacao`.
20. **`components.rs`, `placement_transforms`:** de `pub(crate)` para `pub`, para as cópias dinâmicas (`copies`, `spacing`)
    entrarem na checagem de coordenadas do modelo livre. Teste: `copias_dinamicas_que_saem_do_limite_sao_recusadas`.
21. **`topology.rs`, `split_edge`:** os dois pedaços da aresta partida recebem `curve` e `seam` da aresta original (antes
    saíam sem eles). Sem isso, partir uma aresta de arco ou de círculo deixava o pedaço fora da curva, e apagar a curva
    inteira (`modelo_livre::desenho::apagar`) não o alcançava. Teste: `crates/modelo_livre/tests/desenho.rs`.

## Patches da etapa 2C (parte A, modelo livre)

22. **`model.rs`, `PLANAR`:** de `const` privada para `pub const`, para o desenho do modelo livre usar a mesma tolerância
    de planaridade do núcleo (10 µm) como teto da folga de plano de cada face (`celulas::folga_do_plano`). Nenhum valor
    mudou. Teste: `crates/modelo_livre/tests/folga_de_plano.rs`.

## Como atualizar

Qualquer nova cópia do upstream deve partir do commit fixo, refazer a poda e reaplicar os patches de todas as seções
acima (incluindo a do corte 3D), e atualizar este arquivo com o novo commit.
