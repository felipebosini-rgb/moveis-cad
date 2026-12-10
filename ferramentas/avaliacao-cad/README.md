# avaliacao-cad (ferramenta de avaliação, FORA do programa)

Ferramenta para avaliar bibliotecas de leitura de Rhino 3DM e STEP antes de o programa depender
delas. Não faz parte do programa: tem `[workspace]` próprio, não está em `members` e a raiz a
exclui (`exclude` no `Cargo.toml` da raiz). Assim `cargo build --workspace` do programa não a
enxerga e nenhum codec do cadmpeg entra no programa por ela.

Estado: **ADIADO** (2026-12-10). Ver "Resultado da avaliação de 2026-12-10" abaixo. A ferramenta
fica guardada para reavaliar com os arquivos reais.

Roda **só no Linux**: `avaliar.rs` usa `std::os::unix`, o processo filho roda com `sh -c` e
`ulimit`, e a medida lê `/proc`. Portar para Windows é trabalho pendente.

## Dependências

- `importador` (por caminho): a mesma função de medição de chapa que o programa usa.
- Principal 3DM: `cadmpeg-codec-rhino =0.7.1` (Apache-2.0).
- Principal STEP: `cadmpeg-codec-step =0.7.1` + `cadmpeg-tessellate =0.7.1` (Apache-2.0).
- Reserva STEP: `step-io =0.4.0` (MIT OU Apache-2.0), só para comparação lado a lado.
- Nenhum codec de formato fechado (SolidWorks, CATIA, Inventor, NX) entra. Conferir com
  `cargo tree -e normal,build` antes de qualquer mudança de dependência.

Features: `cadmpeg-3dm`, `cadmpeg-step`, `step-io` (todas ligadas por padrão). Com
`--no-default-features` a ferramenta só tem o `importador`, e serve para medir o que os codecs
acrescentam.

## Licenças

- Codecs principais do cadmpeg (`cadmpeg-codec-rhino`, `cadmpeg-codec-step`, `cadmpeg-tessellate`,
  `cadmpeg-ir`, `cadmpeg-core`, `cadmpeg-container`): **Apache-2.0**. O texto da Apache-2.0 vai
  junto com a ferramenta, no arquivo `LICENSE-APACHE` desta pasta. Os crates publicados não trazem
  arquivo de licença; o texto é o padrão da Apache-2.0, copiado do `self_cell`, que o distribui.
- `self_cell` 1.3.0 (dependência do `cadmpeg-core`): declara "Apache-2.0 OR GPL-2.0-only". Escolhida
  a **Apache-2.0**, a mesma do cadmpeg, para não trazer GPL à ferramenta.
- `step-io` 0.4.0 (reserva STEP): MIT OU Apache-2.0.

## Como rodar

```
cargo run --release -- avaliar <pasta> [--tempo-limite-s N] [--memoria-mb N] [--teto-vertices N] [--saida arquivo.tsv]
cargo run --release -- fuzz <arquivo> <n> --biblioteca cadmpeg-3dm|cadmpeg-step|step-io [--lote N] [--tempo-limite-caso-s N] [--memoria-mb N] [--achados DIR]
cargo run --release -- caso <semente> <i> <saida>          # grava o caso i de um fuzz
cargo run --release -- gerar-3dm <saida.3dm>               # cubo de 10 mm sem malha, pelo writer do cadmpeg
python3 -I scripts/gerar_blocos_step.py <saida.step> <n>   # blocos 60x40x18 mm, para desempenho
cargo test                                                 # só este projeto; nunca `cargo test --workspace` na raiz
```

Dentro do repositório, usar `CARGO_TARGET_DIR=<raiz-do-repositório>/target` e `-j 3`
(máquina de 4 núcleos, 15 GB de RAM).

`avaliar` não é recursivo: ele lê só os arquivos da pasta dada. Os sintéticos e os arquivos
de terceiros ficam em subpastas; rodar `avaliar` em cada uma.

Os achados do `fuzz` vão para `target/avaliacao-fuzz-achados` (relativo ao diretório de trabalho,
ignorado pelo git), ou para o que `--achados DIR` indicar. A pasta é criada na entrada do comando;
se não der para criar, o comando para.

## Onde ficam os arquivos (nunca no GitHub)

Os arquivos reais e os de terceiros ficam na pasta `leitores-cad/` do armazenamento de arquivos do
projeto, fora do GitHub. Dentro dela: os públicos (com `FONTES.md`, com URL, licença e data), os
sintéticos de bloco à mão, os reais, e os relatórios da avaliação e da revisão. Nenhum deles entra
no repositório.

O repositório não guarda nenhum arquivo de terceiros. A única fixture no repositório é
`tests/fixtures/bloco-600x400x18-mm-ap214.step`, que é nossa (sintética, corrigida), e os testes
do 3DM geram o próprio arquivo com o writer do cadmpeg.

## Como a ferramenta mede

Cada arquivo roda em processo filho (`executar`), com tempo limite de parede (pai), `ulimit -v`
e pico de memória por VmHWM. O nome sai anonimizado (FNV-1a de 64 bits, 8 dígitos hexadecimais).

**Sólidos pela estrutura de produtos.** Cada ocorrência de um corpo conta como um sólido, com a
transformação composta do caminho até a raiz. Uma montagem com três ocorrências de um bloco vira
três sólidos. Ocorrências suprimidas na fonte não entram (contadas em observação). Corpo que
nenhuma definição lista entra uma vez na raiz, com observação.

**Triangulação de um corpo, nesta ordem:**
1. malha de render guardada no arquivo: a que o IR liga ao corpo, ou a malha de render do Brep pela
   chave de origem (`object_id` e caminho de instâncias). Na extrusão do Rhino, a malha de cache
   (`….cache-N`) tem a mesma chave e é a malha guardada. A malha de análise não conta;
2. o Brep, triangulado pelo `cadmpeg-tessellate`. Um corpo de extrusão só com tampas (`….caps`,
   sem malha guardada) é recusado com o motivo "extrusão sem malha guardada: só tampas": a lateral
   é superfície procedural sem face no IR, e o tessellate triangula só faces do IR;
3. senão, recusado com motivo.

Malha de render cujo corpo não está no IR (Brep em fallback do codec, ou extrusão só com cache)
entra como objeto próprio, com observação. Malha sem dono no IR (`Unresolved`, p. ex. STEP AP242
só tesselado) entra como malha solta na raiz. Malha de PMI (apresentação) não é geometria e fica
de fora.

**Limites de segurança, antes de triangular:**
- a geometria do Brep é verificada antes do tessellate: superfícies, pcurves dos laços e curvas
  das arestas. Qualquer objeto `{x, y, z}` (ponto, origem ou polo) com coordenada não finita ou
  com |c| > 1e7 mm recusa o corpo com o motivo "geometria do Brep". Os vértices dos laços também
  são conferidos;
- coordenada não finita, ou com |c| > 1e7 mm, recusa a malha de render ou solta com motivo. A
  faixa também é conferida depois da transformação de cada ocorrência (uma montagem pode levar a
  peça para fora da faixa);
- desvio de corda não finito recusa a malha da face;
- teto de vértices por face: `--teto-vertices N` (padrão 20 000). O padrão da biblioteca são
  200 000, e com coordenada absurda cada face leva minutos.

**Percentual de geometria.** O denominador é a contagem da própria ferramenta (sólidos montados),
mais os registros que o censo do codec relata como não transferidos (`object.record-census`,
`decoded X/Y`). Assim a % conta também o que o codec deixou cair.

**Desempenho.** Cada linha do TSV traz `threads` e `cpu_ms`. O cadmpeg usa `CADMPEG_THREADS` quando
definida (lida uma vez por processo, em `cadmpeg-core`); senão, as threads da máquina. A coluna
`threads` registra esse valor. `cpu_ms` é utime + stime do processo, em ms: o Linux conta em ticks
de 1/100 s, então a resolução é de 10 ms.

**Unidade e eixo.** Coordenadas saem em mm (o IR do cadmpeg já normaliza). Eixo Z para cima.

## Colunas do TSV

`arquivo, formato, biblioteca, abriu, tempo_ms, pico_mb, threads, cpu_ms, solidos, convertidos,
pct_convertido, motivos, caixa_mm, triangulos, area_mm2, volume_mm3, chapas, unidade, up_axis,
observacao`. Linhas sem JSON (tempo limite, falha do filho) têm `-` nas medidas.

## Testes

- `cadmpeg.rs`: montagem em memória e montagem STEP (3 ocorrências = 3 sólidos, caixa conferida);
  montagem em dois níveis (ordem de composição); render do Brep substitui a triangulação e não vira
  objeto solto; malha de análise fica de fora; render sem corpo entra com observação (Brep em
  fallback); malha STEP sem dono entra na raiz; extrusão: cache conta como render, tampas sem
  cache são recusadas; coordenada absurda recusa antes de triangular, também na ocorrência e no
  polo de curva de aresta; censo entra no denominador; cubo 3DM sem malha triangula pelo Brep;
  bloco à mão em z = 100 com volume 4 320 000 mm³ (0,01%).
- `fuzz.rs`: a pasta padrão dos achados é relativa.
- `triangular.rs`: validação de pontos (não finito, faixa), desvio não finito, teto chegando ao tessellate.
- `avaliar.rs`: cada linha do TSV tem o mesmo número de colunas do cabeçalho; threads e CPU nas colunas certas.
- `processo.rs`, `analise.rs`: leitura de `/proc/self/stat` e de `--teto-vertices`.

## Resultado da avaliação de 2026-12-10

Veredito: **adiar** os dois formatos (3DM e STEP). Números da revisão independente:

- Build do programa (`cargo build --release -p app`): 568 s sem o cadmpeg, 1 001 s com ele
  (+76%; meta +50%). Binário com strip: 63,3 MB para 105,5 MB (+42,3 MB; meta +30 MB). Nenhuma
  combinação de features passa as duas metas; o gargalo é `cadmpeg-ir` (396 s).
- STEP com curvas, em chapas com furos sintéticas (não são ferragens reais): 1 MB abre em 1,4 s
  (4 threads), 5 MB em 6,2 s. Meta: menos de 1 s. É uma estimativa por baixo. A decodificação domina
  em arquivo plano (24 a 28 bytes de RAM por byte do arquivo).
- `cadmpeg-codec-step` não compila em `wasm32-unknown-unknown` (assert de tamanho de `Value`).
  O CI `wasm.yml` roda `cargo check` no importador; se o cadmpeg entrar, fica atrás de
  `cfg(not(target_arch = "wasm32"))`.
- `step-io` 0.4.0: 0% de conversão numa chapa com furo. Não serve de reserva sozinho.
- 3DM: o cadmpeg abre arquivos mutados em até 184 s com coordenada de 10^155 a 10^303 mm (o
  refinamento do tessellate cresce perto de O(n²)). Com as travas desta ferramenta, os quatro
  casos da revisão são recusados antes de triangular, em cerca de 7 ms cada, com a magnitude no
  motivo (3,2e178; 1,3e155; 5,5e303 mm). A coordenada está num polo de curva NURBS de aresta,
  não num vértice: por isso a checagem cobre a geometria inteira, não só os vértices.

Correções da segunda revisão (com teste; ver "Correções da segunda revisão" no relatório):

- Corrigidos: montagens (3 ocorrências = 3 sólidos, também em dois níveis, no IR e no STEP); malha
  de render do Brep e malha de cache da extrusão, que não contam em dobro; face invertida no bloco
  à mão; malha STEP sem dono, que entra na raiz; Brep com topologia que não monta, que conta pela
  malha de render; coordenada absurda também depois da transformação da ocorrência.
- Não corrigido: extrusão do Rhino sem malha guardada ("Salvar pequeno") é recusada com motivo,
  não triangulada. Extrusão sem tampa e sem cache não aparece no resultado. O step-io dá 1 sólido em
  montagem, então a reserva não serve para comparar montagens. SubD como gaiola continua sem
  tratamento.

## O que reavaliar

1. Com os arquivos reais (`reais/`), em 3DM de Rhino 7 e 8: arquivo normal com malha
   de render, o mesmo com "Salvar pequeno", blocos, polegada, SubD, arquivo grande (50 MB ou mais).
2. STEP: ferragens reais (dobradiça, corrediça, puxador, 0,5 a 5 MB) e painéis com furação.
   Tempo e pico em 1 e 4 threads, na tolerância que mantém a chapa reconhecida.
3. Custo de build no desenho escolhido: dependência direta, feature de release ou executável
   auxiliar (processo filho). Repetir a medida do critério 6 nesse desenho.
4. Windows (critério 7, pendente: CI parado) e máquina de 2 núcleos.
5. Triangulação de curvas no STEP, se a reserva for reconsiderada (monstertruck não foi avaliado).
