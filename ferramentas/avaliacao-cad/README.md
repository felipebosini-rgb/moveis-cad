# avaliacao-cad (ferramenta de avaliação, FORA do programa)

Ferramenta para avaliar bibliotecas de leitura de Rhino 3DM e STEP antes de o programa
depender delas. Não faz parte do workspace do programa: tem `[workspace]` próprio (o
`cargo build --workspace` da raiz não a enxerga) e não está em `members`.

Dependências: `importador` (por caminho, a mesma função de medição do programa) e os codecs
do cadmpeg `=0.7.1` (Apache-2.0) para 3DM e STEP; a reserva do STEP é `step-io =0.4.0`
(MIT OU Apache-2.0). Nenhum codec de formato fechado (SolidWorks, CATIA, Inventor, NX) entra.

## Features

- `cadmpeg-3dm`: leitor de Rhino 3DM (`cadmpeg-codec-rhino`).
- `cadmpeg-step`: leitor de STEP (`cadmpeg-codec-step` + `cadmpeg-tessellate`).
- `step-io`: reserva do STEP (`step-io`), com triangulação própria só de faces planas.

Sem features (`--no-default-features`) a ferramenta só tem o `importador`: serve para medir
o tamanho que os codecs acrescentam.

## Uso

```
avaliacao-cad avaliar <pasta> [--tempo-limite-s N] [--memoria-mb N] [--saida arquivo.tsv]
avaliacao-cad fuzz <arquivo> <n> --biblioteca cadmpeg-3dm|cadmpeg-step|step-io [--lote N] [--tempo-limite-caso-s N] [--memoria-mb N] [--achados DIR]
avaliacao-cad gerar-3dm <saida.3dm>        # cubo de 10 mm sem malha, pelo writer do cadmpeg
python3 -I scripts/gerar_blocos_step.py <saida.step> <n_blocos>   # blocos 60x40x18 mm, para desempenho
```

`avaliar` roda cada arquivo em processo filho (tempo limite, `ulimit -v`, pico de memória via
VmHWM). Os nomes saem anonimizados (FNV-1a de 64 bits, mostrado em 8 dígitos hexadecimais). Cada linha do TSV
traz: formato, biblioteca, abriu, tempo, pico, sólidos, convertidos, motivos do que não virou
triângulo, caixa envolvente em mm, área e volume (teorema da divergência), chapas candidatas,
unidade e observações (perdas do leitor e origem dos triângulos).

`caso <semente> <i> <saida>` grava o caso `i` de um fuzz, para reproduzir um caso isolado.

`fuzz` gera casos mutados de forma determinística (LCG semeado pelo número do caso), em lotes
de processos filhos. Cada caso é anunciado antes de rodar: se o filho cai ou fica sem resposta,
o caso anunciado é o culpado e é classificado (aborto de memória, sinal, tempo limite). Os bytes
dos casos anômalos vão para o diretório de achados (fora do repositório).

## Diagnóstico

Com `AVALIACAO_ETAPAS=1`, o processo filho escreve no stderr a marca de cada etapa (decodificação e triangulação por corpo). Serve para localizar onde um arquivo gasta o tempo.

## Testes

`cargo test` roda só este projeto (nunca `cargo test --workspace` na raiz do programa).

## Não versionado

Arquivos de teste de terceiros e os sintéticos de tamanho grande ficam fora do repositório
(em `/mnt/project-files/leitores-cad/`), conforme o briefing.
