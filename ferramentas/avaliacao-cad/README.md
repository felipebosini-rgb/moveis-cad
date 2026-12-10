# avaliacao-cad (ferramenta de avaliação, FORA do programa)

Ferramenta para avaliar bibliotecas de leitura de Rhino 3DM e STEP antes de o programa depender
delas. Não faz parte do programa: tem `[workspace]` próprio, não está em `members` e a raiz a
exclui (`exclude` no `Cargo.toml` da raiz). Assim `cargo build --workspace` do programa não a
enxerga e nenhum codec do cadmpeg entra no programa por ela.

Estado: **ADIADO** (2026-12-10). Ver "Resultado da avaliação de 2026-12-10" abaixo. A ferramenta
fica guardada para reavaliar com os arquivos reais.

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

## Como rodar

```
cargo run --release -- avaliar <pasta> [--tempo-limite-s N] [--memoria-mb N] [--teto-vertices N] [--saida arquivo.tsv]
cargo run --release -- fuzz <arquivo> <n> --biblioteca cadmpeg-3dm|cadmpeg-step|step-io [--lote N] [--tempo-limite-caso-s N] [--memoria-mb N] [--achados DIR]
cargo run --release -- caso <semente> <i> <saida>          # grava o caso i de um fuzz
cargo run --release -- gerar-3dm <saida.3dm>               # cubo de 10 mm sem malha, pelo writer do cadmpeg
python3 -I scripts/gerar_blocos_step.py <saida.step> <n>   # blocos 60x40x18 mm, para desempenho
cargo test                                                 # só este projeto; nunca `cargo test --workspace` na raiz
```

Dentro do repositório, usar `CARGO_TARGET_DIR=/home/claude/wt-avaliacao/target` e `-j 3`
(máquina de 4 núcleos, 15 GB de RAM).

`avaliar` não é recursivo: ele lê só os arquivos da pasta dada. Os sintéticos e os arquivos
de terceiros ficam em subpastas; rodar `avaliar` em cada uma.

## Onde ficam os arquivos (nunca no GitHub)

- Arquivos de teste públicos (com `FONTES.md`: URL, licença e data): `/mnt/project-files/leitores-cad/publicos/`.
- Arquivos reais do Felipe: `/mnt/project-files/leitores-cad/reais/`.
- Sintéticos de bloco à mão: `/mnt/project-files/leitores-cad/publicos/sinteticos/`.
- Relatório da avaliação: `/mnt/project-files/leitores-cad/relatorio-avaliacao-3dm-step.md`.
- Revisão independente: `/mnt/project-files/leitores-cad/revisao-avaliacao-3dm-step.md`.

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
1. malha de render guardada no arquivo (a que o IR liga ao corpo, ou a malha de render do Brep pela
   chave de origem: `object_id` e caminho de instâncias). A malha de análise não conta;
2. o Brep, triangulado pelo `cadmpeg-tessellate`;
3. senão, recusado com motivo.

Malhas de render e de análise nunca viram objeto solto. Malha de render sem corpo no IR fica
de fora, com observação. Malha de PMI (apresentação) não é geometria e fica de fora.

**Limites de segurança, antes de triangular:**
- a geometria do Brep é verificada antes do tessellate: superfícies, pcurves dos laços e curvas
  das arestas. Qualquer objeto `{x, y, z}` (ponto, origem ou polo) com coordenada não finita ou
  com |c| > 1e7 mm recusa o corpo com o motivo "geometria do Brep". Os vértices dos laços também
  são conferidos;
- coordenada não finita, ou com |c| > 1e7 mm, recusa a malha de render ou solta com motivo;
- desvio de corda não finito recusa a malha da face;
- teto de vértices por face: `--teto-vertices N` (padrão 20 000). O padrão da biblioteca são
  200 000, e com coordenada absurda cada face leva minutos.

**Percentual de geometria.** O denominador é a contagem da própria ferramenta (sólidos montados),
mais os registros que o censo do codec relata como não transferidos (`object.record-census`,
`decoded X/Y`). Assim a % conta também o que o codec deixou cair.

**Desempenho.** Cada linha do TSV traz `threads` (`CADMPEG_THREADS` se definida, senão as threads
da máquina) e `cpu_ms` (utime + stime do processo, em ticks de 1/100 s).

**Unidade e eixo.** Coordenadas saem em mm (o IR do cadmpeg já normaliza). Eixo Z para cima.

## Colunas do TSV

`arquivo, formato, biblioteca, abriu, tempo_ms, pico_mb, threads, cpu_ms, solidos, convertidos,
pct_convertido, motivos, caixa_mm, triangulos, area_mm2, volume_mm3, chapas, unidade, up_axis,
observacao`. Linhas sem JSON (tempo limite, falha do filho) têm `-` nas medidas.

## Testes

- `cadmpeg.rs`: montagem em memória e montagem STEP (3 ocorrências = 3 sólidos, caixa conferida);
  render do Brep substitui a triangulação e não vira objeto solto; malha de análise e malha
  órfã ficam de fora; coordenada absurda recusa antes de triangular; censo entra no denominador;
  cubo 3DM sem malha triangula pelo Brep; bloco à mão em z = 100 com volume 4 320 000 mm³ (0,01%).
- `triangular.rs`: validação de pontos (não finito, faixa), desvio não finito, teto chegando ao tessellate.
- `avaliar.rs`: cada linha do TSV tem o mesmo número de colunas do cabeçalho; threads e CPU nas colunas certas.
- `processo.rs`, `analise.rs`: leitura de `/proc/self/stat` e de `--teto-vertices`.

## Resultado da avaliação de 2026-12-10

Veredito: **adiar** os dois formatos (3DM e STEP). Números da revisão independente:

- Build do programa (`cargo build --release -p app`): 568 s sem o cadmpeg, 1 001 s com ele
  (+76%; meta +50%). Binário com strip: 63,3 MB para 105,5 MB (+42,3 MB; meta +30 MB). Nenhuma
  combinação de features passa as duas metas; o gargalo é `cadmpeg-ir` (396 s).
- Ferragem STEP com curvas: 1 MB abre em 1,4 s (4 threads), 5 MB em 6,2 s. Meta: menos de 1 s.
  A decodificação domina em arquivo plano (24 a 28 bytes de RAM por byte do arquivo).
- `cadmpeg-codec-step` não compila em `wasm32-unknown-unknown` (assert de tamanho de `Value`).
  O CI `wasm.yml` roda `cargo check` no importador; se o cadmpeg entrar, fica atrás de
  `cfg(not(target_arch = "wasm32"))`.
- `step-io` 0.4.0: 0% de conversão numa chapa com furo. Não serve de reserva sozinho.
- 3DM: o cadmpeg abre arquivos mutados em até 184 s com coordenada de 10^155 a 10^303 mm (o
  refinamento do tessellate cresce perto de O(n²)). Com as travas desta ferramenta, os quatro
  casos da revisão são recusados antes de triangular, em cerca de 7 ms cada, com a magnitude no
  motivo (3,2e178; 1,3e155; 5,5e303 mm). A coordenada está num polo de curva NURBS de aresta,
  não num vértice: por isso a checagem cobre a geometria inteira, não só os vértices.

Os defeitos da ferramenta que a revisão achou (montagens e blocos ignorados, malha de render
contada em dobro, face invertida no bloco à mão) estão corrigidos. Ver a seção "Correções" do
relatório.

## O que reavaliar

1. Com os arquivos reais do Felipe (`reais/`), em 3DM de Rhino 7 e 8: arquivo normal com malha
   de render, o mesmo com "Salvar pequeno", blocos, polegada, SubD, arquivo grande (50 MB ou mais).
2. STEP: ferragens reais (dobradiça, corrediça, puxador, 0,5 a 5 MB) e painéis com furação.
   Tempo e pico em 1 e 4 threads, na tolerância que mantém a chapa reconhecida.
3. Custo de build no desenho escolhido: dependência direta, feature de release ou executável
   auxiliar (processo filho). Repetir a medida do critério 6 nesse desenho.
4. Windows (critério 7, pendente: CI parado) e máquina de 2 núcleos.
5. Triangulação de curvas no STEP, se a reserva for reconsiderada (monstertruck não foi avaliado).
