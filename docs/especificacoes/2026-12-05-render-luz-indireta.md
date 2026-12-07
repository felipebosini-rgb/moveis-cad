# Render Realista: luz indireta (fase B, PR B1: BVH e caminho de luz de referência na CPU)

Origem: o plano da fase B do render próprio ("Realista fiel"). O B1 entrega a **base** da luz indireta, sem tela e sem GPU: uma BVH da mesma malha que o Realista desenha e um caminho de luz de **referência na CPU**, com testes físicos. Os PRs seguintes (B2: compute em WGSL; B3: materiais e texturas; B4: remoção de ruído com OIDN; B5: exportação) **não** foram feitos aqui. Estado: implementado na branch `claude/project-thread-mba2ff`; as correções da revisão do PR 39 (travessia, céu contado duas vezes, testes fracos e os recomendados) estão nos commits seguintes ao primeiro. **A composição com a fase A (seção própria abaixo) foi decidida pelo Felipe em 2026-12-05: trocar o céu da fase A pelo calculado.**

## O que faz

O módulo `vista3d::realista::indireta` (`crates/vista3d/src/realista/indireta/`) tem:

- **`bvh`**: monta a BVH com a biblioteca `obvhs` (versão 0.4.0) a partir da `CenaVista` que o Realista desenha, converte-a no **layout plano** que o B2 sobe para a GPU e a percorre na CPU com uma pilha (a travessia que o WGSL repetirá). Reconstrução **cancelável** numa thread (`ReconstrutorDaBvh`, padrão do PR 37) e uma função síncrona (`montar`, `montar_cancelavel`).
- **`ambiente`**: sol, céu e luzes artificiais, das mesmas `OpcoesRealista` da fase A e **nas mesmas unidades** (lux, cd/m², tabela de luzes de 4 vetores). O céu traçado é **físico** (sem `intensidade_ceu`).
- **`composicao`**: a função isolada que soma os canais numa imagem (`compor`, `ModoDaComposicao`). É onde se troca a decisão do Felipe, se for outra.
- **`amostragem`**: o sorteio por hash de `(pixel, amostra, rebatimento, dimensão)` e as transformações de número em direção.
- **`caminho`**: o caminho de luz (raio da câmera, amostragem por cosseno e GGX, luz direta explícita no sol e nas luzes, o céu por sorteio de direção, até 3 rebatimentos por padrão, roleta russa a partir do 2º).
- **`acumulador`**: acumulação progressiva (por passadas de 1 amostra em todos os pixels), em várias threads por faixas de linhas, cancelável, com o contador de amostras inválidas, e a gravação de PNG com a exposição e o AgX de `tom.rs`.

A saída é em **canais separados por pixel** (linear, HDR, `f32` RGB, cd/m², **sem exposição**, soma no acumulador):

| canal | o que é |
|---|---|
| `indireta` | o rebatimento: a luz que chega ao ponto visível **depois de bater em pelo menos uma outra superfície**, vezes a BRDF dele. Sem a luz direta do ponto visível (sol e luzes: da fase A) e sem o céu que ele vê direto |
| `ceu_visivel` | o céu que o ponto visível recebe **diretamente, com oclusão** (o raio sorteado pelo hemisfério que escapa da cena sem bater em nada), físico |
| `direta` (só `OpcoesCaminho::com_direta`) | **só para a imagem de inspeção da CPU**: emissão e luz direta (sol e luzes, com raio de sombra) do ponto visível, e o céu do fundo; sem sombras em cascata nem GTAO, não é a direta da fase A |

Como os canais viram uma imagem é a seção "Composição com a fase A" abaixo.

Unidades: milímetros, eixo Z para cima.

## Como usar

```rust
let bvh = montar(&cena, niveis_opt, &OpcoesBvh::default())?;       // síncrono
let fontes = FontesDeLuz::de_opcoes(&opcoes_realista, bvh.origem, 128);
let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &camera, largura, altura, OpcoesCaminho::default())?;
let mut acc = Acumulador::novo(largura, altura, false);
acumular(&ctx, &mut acc, 64, 0 /* 0 = todos os núcleos */, &|| cancelado());
let hdr = acc.imagem_indireta();                                    // média: cd/m²
let ceu = acc.imagem_ceu_visivel();                                 // o céu direto, com oclusão
assert_eq!(acc.amostras_invalidas(), 0);                            // NaN/infinito zerados, contados
gravar_png(caminho, largura, altura, &hdr, opcoes_realista.exposicao_ev)?;
```

- `acumular(ctx, acc, n, fios, parar)` soma até `n` amostras por pixel, pode ser chamada de novo para continuar (o resultado é o mesmo que o de uma só vez) e devolve quantas **completou**. `parar` é conferido a cada faixa; a passada em curso, se interrompida, é **descartada** (o acumulador fica sempre com um número inteiro de amostras e continua válido).
- `ReconstrutorDaBvh`: uma thread, um pedido por vez; um pedido novo substitui o que espera e uma época atômica faz a montagem em curso ser descartada ao terminar (como a geração de níveis do PR 37).
- `ctx.amostrar_ponto(...)` mede a luz em um ponto qualquer da cena (usado pelos testes físicos e pela bancada).
- Bancada: `cargo run --release -p vista3d --example bancada_indireta -- --cena todas --medir-taxa --salvar PASTA` (opções no cabeçalho do arquivo: `--cena cozinha|cornell|apartamento|todas`, `--largura`, `--altura`, `--amostras`, `--fios`, `--qualidade-bvh rapida|media|lenta`, `--folha N`, `--triangulos-total N`, `--imagem-apartamento`, `--ev`; `--salvar` grava `direta`, `ceu-visivel`, `indireta`, `indireta-mais-2ev` e `soma`). Imprime o tempo e a memória da BVH, o pico de memória do processo (`VmHWM`, Linux) e as amostras por segundo.
- PNG para olhar: `cargo test -p vista3d --test indireta -- --ignored gravar_os_png` (grava em `target/indireta-png/`; `PASTA_PNG` muda a pasta).

## O layout plano (o contrato com o B2)

Três vetores de structs `#[repr(C)]` e `bytemuck::Pod`, sem ponteiros, só índices `u32`. Os tamanhos valem para o `std430`.

| struct | bytes | campos (deslocamento) |
|---|---|---|
| `NoBvh` | 32 | `minimo: vec3<f32>` (0), `contagem: u32` (12), `maximo: vec3<f32>` (16), `primeiro: u32` (28) |
| `TrianguloBvh` | 48 | `v0: vec3<f32>` (0), `aparencia: u32` (12), `e1: vec3<f32>` (16), `cor: u32` (28), `e2: vec3<f32>` (32), `objeto: u32` (44) |
| `MaterialPlano` | 32 | `base: vec3<f32>` (0), `rugosidade: f32` (12), `emissao: vec3<f32>` (16), `metalico: f32` (28) |

- Nó interno (`contagem == 0`): filhos em `nos[primeiro]` e `nos[primeiro + 1]` (sempre vizinhos). Folha: `contagem` triângulos seguidos em `triangulos[primeiro]`. Raiz em `nos[0]`.
- Triângulos já na ordem das folhas; três vértices `v0`, `v0 + e1`, `v0 + e2`; sombreamento chapado e as duas faces valem.
- Materiais indexados direto pelo `IdAparencia` (`materiais[0]` é o de quem não tem aparência).
- Coordenadas em `f32`, em mm, **relativas a `BvhPlana::origem`** (o centro da caixa, em `f64`), o mesmo truque da vista, para um projeto longe da origem do mundo não perder precisão. O viés dos raios é `max(0,05 mm; 2e-6 · extensão)`.
- Travessia: pilha de 96 entradas (`PILHA_MAXIMA`), filho mais próximo primeiro, método das lâminas com folga e Möller-Trumbore nas duas faces. A montagem **falha** (`ErroBvh::ProfundidadeExcessiva`) se a árvore passar disso.

## Decisões técnicas e por quê

- **`obvhs = "0.4.0"`** (única dependência nova, aprovada pelo Felipe; fixada no `[workspace.dependencies]` da raiz com comentário). Sem a feature `parallel`: **sem rayon**. O paralelismo da CPU é `std::thread::scope` e `available_parallelism`. O `Aabb` do `obvhs` é `Pod`, então se constrói por `bytemuck::cast` sem depender de `glam`.
- **A mesma malha que o Realista desenha.** A BVH entra pela `CenaVista` que o `Renderizador` devolve em `cena_desenhada()` (já sem as decorações que o limite do buffer da placa deixou de fora). Para decorações pesadas, com os níveis do PR 37 a BVH usa o nível mais grosso cujo erro cabe em `tolerancia_de_nivel_mm` (padrão 10 mm; `None` = sempre a malha completa; `Some(0)` = nunca um nível). Objetos omitidos (o que o limite do buffer deixou de fora) não entram, e é essa a cena que a fase A também mostra.
- **Vidro fora da BVH.** A fase A não o põe nas sombras nem na profundidade, e a luz o atravessa sem refração (o raio primário também). **Espelho = metal liso** (rugosidade de no máximo 0,08), como a fase A faz sem o reflexo planar.
- **BRDF igual à da fase A** (`brdf_direta` do shader): `difusa/π + D · V · F`, `alfa = rugosidade²`, `f0 = mix(0,04; cor; metálico)`, rugosidade limitada a [0,045; 1]. A direção sai de uma **mistura** (GGX por meio-vetor e cosseno) com a densidade da mistura no peso: sem viés. `ggx` (`amostra_ggx`, `d_ggx`) e `COS_RAIO_DO_SOL` passaram a `pub(crate)` para serem **reaproveitados**, não copiados.
- **Luz direta explícita (NEE)** em cada ponto do caminho: o sol (ponto sorteado no disco, com raio de sombra) e uma luz artificial escolhida com probabilidade proporcional à contribuição estimada (pontual, spot e fita com as fórmulas, o alcance suave e o cone da fase A). A escolha percorre as luzes **duas vezes** (soma dos pesos, depois a soma acumulada até o sorteio), sem vetor de pesos: serve para qualquer número de luzes (antes entrava em pânico acima de 1024, o `MAX_LUZES` da fase A). **O céu não é NEE**: não há raio de sombra para ele; entra pelo raio sorteado pela BRDF, que ao escapar da cena leva o céu (no 1º segmento vira o `ceu_visivel`, nos seguintes a `indireta`). **Para o WGSL do B2**: o mesmo laço de duas passadas, ou a escolha por **reservatório** em uma passada só (um número sorteado por luz), sem array por invocação.
- **Semântica da emissão.** A emissão de uma superfície `y1` que chega ao ponto visível é luz **direta de um emissor** (a fase A não ilumina a vizinhança com emissão), mas entra no canal `indireta` por ser luz que chega por outra superfície. Cuidado: uma luminária com malha emissiva **e** uma `Luz` no mesmo lugar conta **duas vezes** (a `Luz` ilumina a cena toda; a malha emissiva, por sorteio, também). A emissão do **próprio** ponto visível vai no canal `direta` da CPU.
- **Até 3 rebatimentos** (`OpcoesCaminho::rebatimentos`, 1 a 8), **roleta russa a partir do 2º** (`q = min(1, maior canal do peso)`, peso dividido por `q`: sem viés). Um raio a mais depois do último só confere o céu. Estimador não enviesado de caminhos de até `rebatimentos + 1` segmentos: a luz de ordem maior é **cortada** (energia a menos, nunca a mais).
- **Céu em tabela equirretangular** de 512 x 256, assada como a da fase A (Preetham ou HDR, giro e corte de brilho do ambiente), **sem** o fator `intensidade_ceu` (ver a composição abaixo). O B2 lê a mesma tabela; a CPU a amostra com a mesma conta. As luzes artificiais usam a tabela de 4 vetores que a fase A já sobe para a GPU (`LuzesPreparadas::texels`), com as posições relativas à origem da BVH.
- **Determinismo.** Todo número sorteado vem do **`pcg4d`** (Jarzynski e Olano, 2020) sobre `(pixel, amostra, rebatimento, dimensão)`, o primeiro componente da saída (`amostragem::aleatorio`); só `u32` (multiplicação e soma com volta, um deslocamento de 16). A primeira versão encadeava `pcg(pcg(pixel) + amostra)…`, e a revisão mediu que essa cadeia repete a sequência inteira de 63 451 pares de pixels do 1080p com a amostra deslocada; o `pcg4d` não tem isso (teste: nenhum par de pixels do 1080p repete as duas primeiras amostras). O resultado de um pixel não depende de mais nada: é **idêntico com 1 ou N threads**, repetido, e continuando a acumulação. Os valores do hash estão fixados em teste (conferidos em Python independente) para o WGSL repetir a conta bit a bit. A base ortonormal da normal (Duff) trata `-0.0` como positivo (`n.z >= 0`, o `select` do WGSL): com `copysign` a mesma normal de uma parede vertical, conforme o enrolamento do triângulo, dava bases espelhadas e caminhos diferentes.
- **Caixas conservadoras.** O layout plano guarda cada caixa de nó **inflada** em `|c| · 2⁻²⁰ + 1e-4 mm` por canto. As caixas do `obvhs` são justas (os planos são as coordenadas dos vértices) e a travessia por lâminas troca direção nula por `±1e-12`: com a origem **exatamente** num plano de caixa e a direção paralela a ele, a lâmina dava saída em `t = 0` e o nó inteiro era descartado, e o raio atravessava a emenda entre triângulos (a revisão mediu 526 a 2115 divergências em 20 mil raios hostis por cena, na câmera ortográfica de topo, em sombras alinhadas a eixo e em coordenadas redondas de móveis). Com a folga, 0 divergências; só `f32`, sem nada que o WGSL não faça. As caixas valem até `t <= t_max` (e `t_no <= t_melhor`), porque a entrada na caixa arredonda para cima do `t` do triângulo; o triângulo continua valendo só abaixo de `t_max`.
- **`QualidadeBvh::Lenta` não divide triângulos.** O `build_bvh2` do `obvhs` 0.4.0 recebe só caixas e ignora o `pre_split`; `Lenta` é só a busca mais larga e mais reinserção. Cada triângulo está em uma folha só em qualquer qualidade (`triangulos_nas_folhas == triangulos`), e a ordenação por Morton fica em 64 bits (a `slow_build` pediria 128).
- **Montagem sem a segunda cópia dos triângulos.** Os triângulos vão para a ordem das folhas **no lugar** (permutação por ciclos, com um bitmap de 1 bit por triângulo), e não numa segunda cópia de 48 B por triângulo; se os índices do `obvhs` não fossem uma permutação, cai na cópia. O pico do processo na montagem do apartamento **não muda** (863 MiB): ele acontece **dentro** do `obvhs` (as listas do PLOC), antes dessa etapa. O que se ganha é a etapa seguinte, que deixou de somar ~127 MiB a mais.
- **`ReconstrutorDaBvh`.** Tem `Drop` que cancela (fechar a vista deixa a montagem órfã terminar sem entregar e soltar a memória, em vez de segurá-la até o fim); um `avisar` que entra em pânico não derruba a thread nem deixa `rodando = true` para sempre (a fila continua atendendo); e `em_espera()` diz se um pedido ainda não foi pego (os testes usam para saber que a montagem está em curso).
- **Cancelamento consistente.** Cada passada escreve num buffer de rascunho que só é somado ao acumulador se a passada termina. O `obvhs` não é interrompível por dentro (a árvore de 2,8 milhões de triângulos leva ~2 s): por isso o `ReconstrutorDaBvh` roda **uma só thread** por vez e descarta o resultado vencido.
- **Sem `(1 − F)` no difuso.** A difusa da fase A não tira o Fresnel do lobo difuso (`difusa/π`), e o caminho repete isso de propósito (é a mesma BRDF): em ângulo rasante o albedo passa de 1 (1,0028 com base 0,8 a 75°). Anotado para o **B3** (conservação de energia).
- **Amostras inválidas.** O caminho zera em silêncio uma amostra NaN ou infinita; agora ela é **contada** (`AmostraDoPixel::invalida`, `Acumulador::amostras_invalidas`): numa cena sã o número é 0, e um número que cresce é defeito (ou céu HDR com NaN). O B2 deve ter o mesmo contador.
- **Texturas.** Vale a `cor_base` (a cor de reserva que a fase A guarda como média da textura nos exemplos). A cor média real por textura é do B3.

## Composição com a fase A (O2): decidida pelo Felipe

**O problema** (medido na revisão do PR 39). O plano aprovado dizia "B soma só o rebatimento: `imagem = direta (fase A) + indireta`". Mas a luz de ambiente da fase A (`shader.wgsl`: SH de irradiância × `intensidade_ceu` × `ao_multibounce`, mais a cubemap especular) **não tem oclusão** além do GTAO de tela, e `intensidade_ceu` (0,35 na cozinha) é, nas palavras da própria opção, a **compensação de a fase A não ter iluminação global**. Somar a indireta traçada a esse ambiente conta duas vezes a luz que entra no cômodo. Na cozinha às 10 h, só difuso, cd/m²:

| ponto | indireta do B1 (antes) | céu visto de verdade (×0,35) | ambiente da fase A ≈ céu aberto ×0,35 (antes do GTAO) |
|---|---|---|---|
| azulejo sob o armário | 271 | 270 | 953 |
| parede direita | 407 | 499 | 1865 |
| piso no meio | 379 | 400 | 2125 |

O ambiente da fase A é de 3,5 a 5,3 vezes o céu que o ponto de fato vê e de 2,3 a 5,6 vezes a indireta que seria somada por cima. E o B1 original multiplicava o céu traçado de verdade (com oclusão) pelo mesmo 0,35, o que tirava ~65 % da luz que entra pela janela.

**O que o B1 faz agora** (a opção recomendada ao Felipe):

1. O céu traçado é **físico**: sem `intensidade_ceu`.
2. O caminho devolve **canais separados**: `indireta` (rebatimento) e `ceu_visivel` (o céu que o ponto visível recebe direto, com oclusão), os dois no acumulador e determinísticos.
3. A composição, em `composicao::compor`:

```text
em movimento (câmera andando):   imagem = direta_sem_ambiente + ambiente_da_fase_a              (a fase A, como hoje)
luz indireta ligada (parada):    imagem = direta_sem_ambiente + ceu_visivel + indireta
```

onde `direta_sem_ambiente` é a luz direta da fase A **sem o termo de ambiente sem oclusão** (sol com as sombras, luzes artificiais, emissão; **sem nenhum dos dois termos de ambiente** da fase A: o SH difuso com `ao_multibounce` **e** a cubemap especular pré-filtrada com `oclusao_especular`, ambos × `intensidade_ceu`). O `ceu_visivel` é o céu visto por um raio sorteado pela BRDF completa (lobos difuso e especular), então os dois termos saem; se ficasse a cubemap especular, o reflexo do céu contaria duas vezes. `ceu_visivel` e `indireta` **substituem** o ambiente da fase A, que é a aproximação de ambos.

Neste PR a fórmula vale para a **imagem de inspeção da CPU** (`Acumulador::imagem_soma`: direta da CPU + `ceu_visivel` + `indireta`) e para esta especificação; a **fase A na GPU só muda no B2**.

**Decidido (Felipe, card, 2026-12-05 14:40 UTC):** com a câmera parada e a luz indireta ligada, o céu sem oclusão da fase A sai e entram `ceu_visivel` + `indireta`; em movimento fica igual à fase A. O B2 aplica isso na GPU. A composição está isolada em `composicao.rs` (uma função de dez linhas e um teste) e `FontesDeLuz::intensidade_ceu` continua guardado, para trocar sem mexer no caminho. Alternativas já discutidas: manter o ambiente da fase A e somar só o rebatimento com um fator próprio no céu traçado (volta a contar o céu duas vezes, atenuado); ou um parâmetro próprio de intensidade do céu na luz indireta.

## Medidas

CPU de 4 núcleos, `--release`, `CARGO_INCREMENTAL=0`, qualidade de BVH `Media`, 4 triângulos por folha, `bancada_indireta --cena todas --medir-taxa`.

**BVH**

| cena | triângulos na BVH | tempo (conversão + árvore) | nós (folhas) | profundidade | buffers planos | pico de memória do processo |
|---|---|---|---|---|---|---|
| cozinha de teste | 1488 (+12 de vidro fora) | < 10 ms | 983 (492) | 22 | 0,1 MiB (69,5 B/triângulo) | 89 MiB (a cena: 88 MiB) |
| caixa de Cornell | 84 | < 10 ms | 59 (30) | 9 | < 0,1 MiB | 113 MiB (a cena: 113 MiB) |
| apartamento | 2.777.268 | 2,37 s (0,10 s + 2,08 s do `obvhs`) | 1.819.933 (909.967) | 46 | **182,7 MiB** (nós 55,5 + triângulos 127,1; 69,0 B/triângulo) | 863 MiB (a cena inteira, sem BVH: 96 MiB; depois da montagem 315 MiB) |

O pico de 863 MiB é do `obvhs` durante a construção (listas intermediárias do PLOC); depois dela ficam só os 182,7 MiB dos buffers planos e a cena (**medido de novo depois das correções da revisão: 863 MiB, igual**, porque o pico está dentro do `obvhs`; a permutação no lugar tira ~127 MiB só da etapa seguinte). É a memória da **CPU**; no B2 os 182,7 MiB sobem para a GPU, fora do orçamento atual do Realista (a conferir lá). O "~0,3 GiB" que a primeira versão do código dizia para a BVH de 2,8 milhões estava errado: são **182,7 MiB** nos buffers planos (e ~0,85 GiB só durante a montagem).

**Com os níveis do PR 37** (medida do revisor, tolerância de 10 mm): o apartamento cai para **201 172 triângulos, 9,2 MiB de triângulos + 4,2 MiB de nós**. A geração dos níveis leva ~90 s, e até lá vale a malha completa.

**Caminho de luz da CPU** (4 threads, 3 rebatimentos, BRDF completa, sem a luz direta da CPU; medidas da primeira versão. **Depois das correções da revisão** a cozinha mediu 2,09 Mamostras/s a 540p e 2,26 a 1080p (de 9 a 12 % menos: o `pcg4d`, o canal a mais, a escolha de luz em duas passadas; as medidas variam ~5 % de uma execução à outra):

| cena | 960 x 540 (540p) | 1920 x 1080 (1080p) |
|---|---|---|
| cozinha | 2,29 Mamostras/s = **4,4 amostras por pixel por segundo** | 2,57 Mamostras/s = **1,24 amostras por pixel por segundo** |
| Cornell | 2,53 Mamostras/s (4,9 spp/s) | 2,60 Mamostras/s (1,25 spp/s) |
| apartamento (2,8 M triângulos, sem níveis) | 1,18 Mamostras/s (2,3 spp/s) | 1,14 Mamostras/s (0,55 spp/s) |

Ou seja, 64 amostras por pixel a 540p levam ~15 s na cozinha: a CPU serve de **referência e de reserva**, não de caminho interativo.

## Testes (e se reprovam sem a função)

32 testes unitários em `realista/indireta/` e 26 de integração (+1 ignorado, que grava PNG) em `crates/vista3d/tests/indireta.rs` (a primeira versão tinha 23 e 12; os 9 e 14 novos vêm das duas revisões do PR 39). As conferências físicas usam a cozinha de teste, uma caixa de Cornell (`vista3d::exemplos::cornell_de_teste`, nova) e cômodos fechados e ao ar livre montados no teste.

- **BVH = força bruta**: raios aleatórios (3000 na cozinha, com `Rapida` e `Media`; 1500 num apartamento reduzido), a grade de pixels da câmera da cozinha, a qualidade `Lenta` (sem divisão de triângulos); `ocluido` concorda com `interseccao`. Raios paralelos aos eixos e com origem dentro da caixa não dão NaN.
- **Raios hostis (O1)**: 20 mil raios por cena (cozinha, Cornell, cômodo fechado com uma caixa) e por configuração (`Rapida`/1, `Media`/4, `Lenta`/8) com a origem **exatamente nos planos das caixas** (coordenadas de vértices, também em duas coordenadas ao mesmo tempo), direções alinhadas a eixo com `±0`, quase alinhadas (`1e-20`, `-1e-38`), mirando vértices e arestas, e `t_max` = 1e30, = o acerto, 1 ulp acima, +1e-5: **0 divergências** contra a força bruta (só se tolera o que a **geometria exata em `f64`** não confirma: o raio que passa fora do triângulo, que o Möller-Trumbore em `f32` da força bruta acha por erro de `u, v` perto das arestas, e o `t` exato logo depois do `t_max` por até ~16 épsilons de `f32` por `1/cos`; confere com várias sementes). Sem as caixas conservadoras, 326 divergências na cozinha `Rapida`/1 (e o teste da emenda de dois triângulos falha). Cômodo fechado: 20 mil raios mirando vértices não vazam, e BVH e força bruta escapam igual. Níveis do PR 37: a malha completa, o nível grosso (menos triângulos) e a tolerância zero (volta à completa).
- **Layout**: tamanhos e deslocamentos do `std430` conferidos **em tempo de compilação** (`const _: () = assert!(...)`, com `size_of`, `align_of` e `offset_of`) e por teste (o naga, o compilador de WGSL do wgpu, deu os mesmos spans e offsets na revisão), `validar()` (cobertura de todos os triângulos, caixas que envolvem o que há abaixo, índices). Precisão longe da origem do mundo. Vidro, triângulos degenerados e aparências inválidas ficam de fora.
- **Canais e composição (O2)**: num chão aberto sob um céu uniforme a `indireta` é **exatamente 0** e o `ceu_visivel` é o céu físico (1000, **sem** o 0,35 de `intensidade_ceu`); sob um telhado, o `ceu_visivel` é 0; a imagem de inspeção é `(direta + ceu_visivel) + indireta` em cada pixel; `compor` troca o ambiente da fase A por `ceu_visivel + indireta`. NaN no céu: a amostra é zerada e **contada**.
- **Antes sobreviviam 6 mutações (O3)**: o **albedo direcional** do sorteio misto contra a integral numérica independente da BRDF da fase A em 8 combinações de ângulo, rugosidade e metal (erro < 2 %; mata Fresnel sem Schlick e a pdf errada); o **sol** num chão aberto é `ρ/π · E · cos θ`; a NEE das **três luzes da cozinha** (fita pela integral, spots pelo cone da fase A) a 3 %; **sombras**: o ponto sob um bloco recebe **exatamente 0** do sol e da lâmpada (e fora da sombra, não); um **cômodo fechado** com sol e céu fortes lá fora não recebe nada (direta, indireta e `ceu_visivel` 0); a **mesma cena com o enrolamento dos triângulos invertido** dá a mesma imagem (mata a normal que não vira).

**Mutações** (as 12 do `mutacoes.py` da revisão, adaptadas ao código novo, mais 6 que cobrem as correções; uma linha cada, com `cargo test -p vista3d --lib realista::indireta` e `--test indireta`): **todas mortas**, exceto a M18 (a escolha de luz sem o fallback da "última com peso": mutante equivalente, porque a soma acumulada final é exatamente a soma total e `alvo < soma`; o fallback é só defesa). Mortas: M1 céu do ponto visível na indireta (3 testes), M2 direta do ponto visível na indireta, M3 pdf sem a mistura GGX, M4 NEE sem `1/p` (o teste das luzes da cozinha), M5 sol sem sombra, M6 roleta sem `1/q`, M7 folha com `t_max`, M8 luzes sem sombra, M9 hash sem o rebatimento, M10 normal que não vira (o teste do enrolamento invertido), M11 Fresnel sem Schlick (o albedo direcional), M12 roleta desde o 1º, M13 caixas sem a folga conservadora, M14 céu com `intensidade_ceu`, M15 base ortonormal com `copysign`, M16 caixa só com `t < t_max`, M17 amostra inválida sem contar. (As 12 da revisão: M1, M4, M5, M8, M10 e M11 eram as que sobreviviam.)
- **Determinismo**: a imagem é **idêntica** com 1, 4 e 7 threads, repetida, e em 2 + 4 amostras contra 6 de uma vez. O cancelamento no meio deixa o acumulador igual a ter pedido o mesmo número de amostras (e se pode continuar); cancelar antes de começar não soma nada.
- **Convergência**: contra uma referência de 1024 amostras, o erro cai ao subir as amostras (4, 16, 64) e o ruído entre metades independentes cai ~2x a cada 4x de amostras.
- **Caixa de Cornell**: a parede branca do fundo perto da vermelha fica mais avermelhada (R/G ≥ 1,2x o controle) e perto da verde, mais esverdeada (≤ 0,85x). O controle com as duas paredes brancas é simétrico (a lâmpada de 4000 K deixa o branco um pouco quente, por isso a tinta se mede contra o controle).
- **Cozinha**: o azulejo logo abaixo do armário aéreo é mais escuro (< 0,85x, > 0,1x) que a parede aberta do outro lado, na mesma altura e com o mesmo material; a parede ao lado do painel de carvalho fica mais laranja (R/B ≥ 1,15x) do que com o mesmo painel trocado por um cinza de mesma luminância, e o brilho muda menos de 25 %.
- **Forno branco**: (a) cômodo fechado em que toda superfície emite `Le` e reflete `ρ` (só difuso): com K rebatimentos a luz é exatamente `a · Le · (1 + ρ + … + ρᴷ⁻¹)` (conferido para `ρ = 1` com K = 3 e 6, a 1e-4, e para `ρ ≈ 0,5` com K = 3 e 5, a 1 %); (b) com a BRDF completa (o lobo especular com F0 = 0,04 soma um pouco) a média fica entre 295 e 345 para `Le = 100` e nenhum pixel é NaN ou infinito; (c) sob um céu uniforme `Ls`, uma superfície branca difusa nunca passa de `Ls`, o ponto aberto dá exatamente `Ls` e a radiância cresce com os rebatimentos (1, 3, 8) sem nunca ultrapassar o céu.

## O que não entrou e limitações (pendências)

- **B2 a B5 não foram feitos**: compute em WGSL, materiais com textura (a cor média de cada textura), remoção de ruído com OIDN e exportação. O layout e a tabela do céu já estão prontos para o B2, com o hash fixado em teste.
- **Sem refração no vidro** (a luz o atravessa) e sem reflexo planar do espelho (metal liso).
- **Sem iluminação por luz de área de verdade**: materiais emissivos só iluminam por sorteio de direção (ruído alto em fontes pequenas e fortes); as luzes artificiais da cena são pontos, spots e fitas, não emissão de malha.
- **O corte em 3 rebatimentos** perde energia de ordem maior (cômodos muito claros ficam um pouco escuros); `rebatimentos` vai até 8.
- **A BVH do apartamento** de 2,8 milhões de triângulos custa ~182,7 MiB na GPU e um pico de ~0,86 GiB na CPU na montagem; a bancada mediu a malha completa (sem níveis de detalhe); com os níveis do PR 37 (tolerância padrão de 10 mm) o número de triângulos deve cair, mas essa medida não foi feita.
- **A imagem "direta + indireta" da CPU** não tem sombras em cascata nem GTAO: serve para inspecionar, a fase A continua sendo a luz direta do render.
- **Sem teste de GPU** neste PR (não há GPU nele).

### Pendências obrigatórias para o B2 (da revisão do PR 39)

1. **Limite de `storage binding`.** O buffer de triângulos do apartamento sem níveis tem 127,1 MiB (2 777 268 × 48 B): **99,3 %** dos 128 MiB do `max_storage_buffer_binding_size` padrão (97,7 % com 2,73 M triângulos na sonda). Qualquer cena um pouco maior falha na validação, e a fase A só limita a cena pelo `max_buffer_size` (256 MiB), então aceita cenas cuja BVH não cabe num binding. O Slint abre o dispositivo com `downlevel_webgl2_defaults` (sem storage). O B2 tem de: na **abertura manual**, pedir o limite que o adaptador oferece; se não couber, **dividir o buffer** (por exemplo geometria de 36 B e atributos de 12 B, ou dois bindings) ou cair para os **níveis** (com os do PR 37 a 10 mm o apartamento tem 201 172 triângulos: 9,2 MiB + 4,2 MiB de nós) ou para a CPU. A decisão de não dividir no B1 se justifica por depender dos limites que o B2 negociar.
2. **Ponto primário.** Tirá-lo do **G-buffer ou da profundidade da fase A**, não do raio na BVH: a navegação da fase A usa nível de detalhe por erro de tela, a imagem final usa a malha completa e a BVH usa 10 mm, então a silhueta difere. Devolver a indireta **demodulada** (dividida pelo albedo do ponto) e multiplicar pelo albedo com textura da fase A (hoje vale a `cor_base`). Com **vidro na frente**, a indireta da superfície de trás tem de passar pela transmissão do vidro (ou entrar antes do passe de vidro).
3. **Pilha da travessia em WGSL.** A pilha de 96 `u32` + 96 `f32` por invocação (768 B privados) pesa na ocupação: considerar pilha curta ou só `u32` (a distância de entrada se recalcula). Evitar o vetor de luzes (a escolha da luz já é sem vetor: duas passadas, ou reservatório).
4. **Comparação GPU × CPU estatística.** O hash é idêntico bit a bit, mas `sin`, `cos`, `pow` e FMA diferem: comparar estatisticamente, não pixel a pixel. A travessia depende do ulp (daí o `<=` e as caixas conservadoras). Usar `n.z >= 0` (e não `sign`) na base ortonormal, como a CPU.
5. **Composição (O2).** Ao ligar a indireta, desligar os **dois** termos de ambiente da fase A (o SH difuso com `ao_multibounce` e a cubemap especular com `oclusao_especular`), conforme a decisão do Felipe (seção da composição).
6. **Latência do cancelamento.** O `obvhs` não para por dentro: a montagem vencida vai até o fim antes da nova (~0,43 s num apartamento de 1,5 M triângulos; até ~2,1 s em 2,8 M). A interface deve manter a indireta anterior. Memória transitória: a BVH antiga (183 MiB) + o pico da nova (~0,85 GiB) + a cena.
7. **Para o B3 e o B5.** B3: cor média das texturas, conservação de energia (o difuso sem `(1 − F)`) e teto de brilho padrão só para `k ≥ 2` (metal liso com sol dá vagalumes). B5: exportação em blocos: o índice do pixel é o da imagem inteira e o `ContextoDoCaminho` não tem deslocamento de janela.
8. **P1. Espelho e vidro na composição.** O espelho plano da fase A devolve o reflexo planar e sai cedo (`shader.wgsl:620-623`). No B1 o espelho é metal liso, então `ceu_visivel` + `indireta` de um pixel de espelho **já são** o reflexo: somá-los ao reflexo planar conta a cena duas vezes. Com a indireta ligada, usar um ou outro, nunca os dois. O vidro reflete `cubemap × intensidade_ceu` (`shader.wgsl:710-712`): continua sem oclusão e no fator 0,35, enquanto o resto da imagem passa ao céu físico; decidir o que fazer com ele.
9. **P2. Transição parado / em movimento.** Ao parar a câmera o interior fica até +46 % mais claro (azulejo) ou igual (piso) em relação à fase A, e isso antes do GTAO, que escurece mais a fase A. Prever uma transição (mistura no tempo) e reconferir a exposição da cozinha (EV 12,5 foi calibrada com o 0,35 de `intensidade_ceu`).
10. **P3. Escolha de luz com visibilidade.** O peso da escolha não vê a oclusão, e onde as luzes fortes estão ocultas a luz útil sai raramente (~1e-5): sem viés, mas com ruído. No WGSL, o reservatório pode usar um raio de sombra por candidato barato, ou ao menos descartar as luzes atrás do plano do receptor.

---

# B2: o caminho de luz em compute WGSL e a acumulação progressiva na vista Realista

Branch `claude/project-thread-wz8bk1` (só commits locais). O B2 leva o caminho de luz do B1 para a GPU, abre o dispositivo do Slint à mão para ter compute e pôr a luz indireta na vista Realista, com a câmera parada. **Fora do B2**: materiais com textura no rebatimento, remoção de ruído, exportação e o vidro (B3 a B5, abaixo).

## O que o B2 faz

1. **Abertura manual do dispositivo** (`vista3d::abertura`, `app::abertura_gpu`). O Slint abria com `downlevel_webgl2_defaults` (sem compute nem armazenamento). Agora o programa abre `wgpu` com `WGPUConfiguration::Manual`: cria a instância com **os mesmos backends do modo automático do Slint 1.19.1** (sem o GL, sem o Metal fora da Apple, sem o DX12 fora do Windows; `backends_do_slint`), escolhe o adaptador (`WGPU_ADAPTER_NAME`, senão o melhor **que não seja de CPU** pela preferência de energia; só cai num `DeviceType::Cpu` se não houver outro), pede os limites que a placa oferece (`max_storage_buffer_binding_size`, buffers de armazenamento por estágio, tamanho do grupo de trabalho) e decide, por uma função pura (`decidir_limites`), se a luz indireta vale (compute, 7 buffers de armazenamento, binding de pelo menos 32 MiB). Se a abertura falha por qualquer motivo, volta ao modo `Automatic` de antes: o programa nunca deixa de abrir por isso. O motivo de não haver luz indireta vira um aviso de uma linha no terminal e o botão fica "indisponível".
2. **O caminho de luz em WGSL** (`indireta/caminho.wgsl`, `indireta/gpu.rs`): o mesmo algoritmo da CPU. Hash `pcg4d` em `(pixel, amostra, rebatimento, dimensão)` **igual bit a bit**; travessia da BVH com pilha de `u32` (384 B por invocação, metade da do B1) e raios hostis (origem nos planos das caixas, direções com `±0`, mirando vértices); base ortonormal com `n.z >= 0`; luz por duas passadas (sem vetor); roleta russa a partir do 2º rebatimento; canais `indireta` e `ceu_visivel`; contador atômico de amostras inválidas. Dois modos de ponto primário: **raio da câmera** (igual à CPU, para os testes e a bancada) e **G-buffer da fase A** (profundidade, normal, albedo com textura, rugosidade e metálico; o resultado sai dividido pelo albedo, a composição o multiplica de volta). **Divisão do buffer de triângulos em até 2 bindings** (`planejar_bindings`, pura) quando um só passa do limite; com um limite menor que o necessário o envio devolve `ErroDeEnvio::NaoCabe` (sem pânico e sem erro de validação).
3. **Acumulação progressiva e composição** (`render/indireta_vista.rs`, `compor.wgsl`, `fs_gbuffer` em `shader.wgsl`). Com `luz_indireta` ligada (`OpcoesRealista`, desligada por padrão; teto `amostras_indireta_maximas` de 1 a 1024) e a câmera parada há 300 ms, a vista:
   - na **primeira** passada de um quadro novo desenha a fase A duas vezes até antes do vidro: o cache **A** (com o ambiente) e o **B** (sem os dois termos de ambiente: o SH difuso com `ao_multibounce` **e** a cubemap especular, controlados pelo flag `p7.y` dos uniformes); grava o G-buffer e zera o acumulador;
   - em **cada** quadro soma as amostras que cabem em ~30 ms (o custo **por passada** vem de `on_submitted_work_done` e é usado como está; o lote cresce **no máximo o dobro** do anterior), até o teto;
   - **compõe** na GPU: `B + exposição × (ceu_visivel + indireta) × albedo`, misturado com A por `min(1, amostras / 8)` (P2: sem salto de brilho quando a câmera para), antes da curva de tom; depois **redesenha o vidro** (o da fase A) por cima, e vêm o tom e o passe final de sempre;
   - **espelho planar** (P1) e **céu** ficam com a fase A: o G-buffer marca o espelho com metálico −1 e o compute não o conta; o pixel é o de A.
   Em movimento a vista é a fase A **byte a byte** (testado). A chave do quadro (uniformes, luzes, cena, tamanho, opções) decide o reinício; sem mudança, os quadros seguintes pulam sombras, GTAO e os caches.
4. **BVH** pela `ReconstrutorDaBvh` (thread, cancelável) com a cena que o renderizador desenha. A primeira tentativa usa a malha completa; se nem dividida em 2 bindings ela cabe, tenta uma vez com os **níveis de detalhe**; se ainda não couber, ou se a montagem falhar, a vista segue como a fase A e o motivo vai para `EstadoDaIndireta::Indisponivel` e para `avisos` (`decidir`, `se_nao_couber`, funções puras com testes).
5. **App**: botão "Luz indireta: …" (desligada, preparando a cena…, 128/1024, 1024 (completa), indisponível) ao lado do de compatibilidade; um relógio de 100 ms dá a câmera por parada e pede quadros; `Renderizador::definir_camera_parada`, `pede_novo_quadro`, `estado_da_indireta`.
6. **Memória**: `MemoriaRealista::indireta` (BVH, fontes, acumulador, os dois caches e o G-buffer) entra no `total()`. Por pixel: acumulador 24 B + caches 16 B + G-buffer 16 B = **56 B**; a 1920 × 1080 são **116 MiB**, mais a BVH (apartamento de 2,8 M triângulos: 182,7 MiB; cozinha: 0,1 MiB) e as fontes (2 MiB). Medido na cozinha a 160 × 120: 3,12 MiB (o total do Realista passa de 14,5 para 17,6 MiB).

## Decisões técnicas e por quê

- **Flag `p7.y` em vez de zerar `intensidade_ceu`** para tirar o ambiente do cache B: `p0.y` também escala o reflexo do vidro, e o vidro tem de continuar como na fase A. O céu desenhado (`fs_ceu`) também não usa `p0.y`.
- **Dois caches antes do vidro** e o vidro redesenhado depois da composição: o vidro multiplica o que está atrás dele; compor depois dele deixaria a luz indireta passar sem a transmissão. (A luz indireta que o vidro deixa passar continua pendência do B3.)
- **G-buffer com o mesmo material do `fs_principal`** (`fs_gbuffer` chama o mesmo `carrega_material` e `perturba_normal`): a silhueta e o albedo com textura são os da fase A (pendência 2 do B1).
- **Só na vista** (um quadro, sem janela, não é imagem final): a exportação e a imagem final não usam a luz indireta neste PR (B5).
- **Passadas adaptativas** em vez de um número fixo: o custo varia de 10× entre uma Intel UHD 620 e uma placa dedicada.
- **Luz indireta desligada por padrão (M8)**: o brief pedia ligada quando há compute. Fica **desligada** porque não há medida em placa de verdade: o tempo por quadro (A2) e a compilação do pipeline no FXC/DX12 (A4) são desconhecidos, e a opção troca a imagem da vista parada (+10 % de brilho na cozinha, ver P2). Ligar por padrão é uma linha em `OpcoesRealista::default` e depende da decisão do Felipe depois das medidas em placa de verdade.
- **Sem dependência nova**: wgpu 30, `bytemuck` e `obvhs` já existiam; sem `rayon`.

## Correções da revisão do PR 42

A revisão independente (`revisao-pr42.md`, com sondas e mutações) apontou um bloqueante e seis importantes. Cada um foi corrigido e tem teste que reprova sem a correção.

| achado | o que era | o que foi feito | teste |
|---|---|---|---|
| **A1** (bloqueante) | `planejar_indireta` chamava `decidir` com as amostras do acumulador **velho** e só depois descobria a chave nova e zerava: depois de completar o teto, mexer a câmera ou redimensionar deixava a vista em 1 amostra e `pede_novo_quadro()` falso, para sempre | a ordem do quadro é **preparar** (BVH, pipelines, alvos, acumulador) → **chave e reinício** (zera o acumulador, reenvia as fontes) → **decidir** com as amostras que valem. `estado_da_acumulacao` (pura) é recalculada depois de somar: o estado nunca fica um quadro atrasado (M3) | `depois_de_completar_o_teto_mexer_a_camera_e_parar_volta_a_acumular` e `..._redimensionar_...` (sondas S4 e S5), `depois_de_completar_o_reinicio_volta_a_acumular` (unitário) |
| **A2** | `CaminhoGpu::acumular` já guardava o tempo **por passada** e `planejar_indireta` dividia de novo pelo lote anterior: o custo "caía" a cada quadro e as passadas iam de 1 a 64 (quadros de 575 a 890 ms) | o custo é usado como está; o lote cresce **no máximo o dobro** do anterior (`passadas_do_quadro(ms, restantes, anterior)`). A medida continua vindo de `on_submitted_work_done` (pode medir latência): `TIMESTAMP_QUERY` fica para o B3 | `o_orcamento_do_quadro_cresce_no_maximo_o_dobro_e_respeita_os_30_ms` (S1: lotes de 1 a 2 passadas com 10,6 ms por passada no lavapipe, antes 64), `a_cadeia_medida_para_plano_nao_divide_o_custo_duas_vezes` |
| **A3** | a cena da BVH era identificada por `Arc::as_ptr` (um endereço): solta a cena velha, a nova nascia no mesmo endereço e a vista parada ficava com a cena velha (problema ABA) | `RecursosIndireta` guarda o `Arc<CenaVista>` e compara com `Arc::ptr_eq` (como o HDR em `render.rs`); a chave do quadro usa uma **versão** que sobe a cada cena nova. O endereço da velha não pode ser reaproveitado enquanto ela está guardada | `a_cena_velha_fica_viva_ate_a_bvh_trocar_e_a_cena_nova_aparece` (S2c: a `Weak` da cena velha continua viva entre a troca e a BVH nova, e a imagem final é a da cena nova) |
| **A4** | o wgpu 30 dá **pânico** em todo erro fora de escopo e o PR só capturava `Validation`: um erro `Internal` do compilador do backend (FXC/DXC, GLSL, Metal), buffers e alvos de até centenas de MiB sem `OutOfMemory`, e os pipelines do G-buffer e da composição sem escopo nenhum; os 4 pipelines de **teste** (`hash`, `raios`, `amostragem`, `ceu`) eram compilados a cada abertura | `gpu::com_escopos_de_erro` (`Validation` + `Internal` + `OutOfMemory`) em volta dos pipelines (caminho, G-buffer, composição), da BVH, das fontes, do acumulador e dos alvos; o erro vira `ErroDeEnvio::Recusado` e a vista segue como a fase A com um aviso. As entradas de teste só viram pipeline **sob demanda** (`pipeline_de_teste`, guardado) | `buffers_que_a_placa_recusa_viram_erro_e_nao_panico` (acumulador maior que o `max_buffer_size` real: antes pânico), `os_pipelines_das_entradas_de_teste_so_sao_compilados_sob_demanda`. **Não testado aqui**: o erro `Internal` real do FXC (sem Windows) e o tempo de compilação no DX12 |
| **A5** | a instância manual não aplicava a máscara de backends do modo automático (o GL entrava na disputa) e, com a preferência de potência `None`, o primeiro adaptador enumerado vencia (até um lavapipe, em CPU, sem aviso); a documentação dizia que "o Slint avisa" se a placa não apresenta na janela | `backends_do_slint` (cópia de `default_backends_to_avoid` e `mask_backends` do `i-slint-core` 1.19.1, conferidos no código); `escolher_adaptador` prefere o que não é de CPU (`indice_do_melhor_adaptador`, pura, com a ordem do wgpu) e só usa CPU se não houver outro; documentação corrigida: **o Slint não avisa**, o femtovg-wgpu faz `unwrap` ao configurar a superfície. Mantida a abertura **Manual** (aprovada no plano) com a volta ao `Automatic` se a criação falhar | unitários da máscara (3 plataformas e a escolha explícita) e da escolha do adaptador; `a_instancia_com_a_mascara_do_slint_nao_enumera_o_gl_e_a_escolha_nao_prefere_a_cpu`. **Risco aceito**: o adaptador é escolhido sem a janela; em máquinas com mais de um adaptador em que o primeiro não é o da tela o programa pode cair ao abrir a janela (`WGPU_ADAPTER_NAME` escolhe outro). A alternativa (`Automatic` com os limites calculados) tem o risco menor de a criação ser recusada dentro do Slint, sem segunda tentativa: **decisão do Felipe** |
| **A6** | quando o acumulador não cabia no binding, `r.fase = Indisponivel`: diminuir a janela não trazia a luz indireta de volta (só trocar a cena ou desligar e ligar) e os alvos ficavam alocados | a falta de espaço do **acumulador ou dos alvos** vai para `sem_espaco`, um campo **por tamanho de quadro**, separado do estado da BVH; os alvos e o acumulador são **soltos** e o tamanho menor volta a acumular sem refazer a BVH | `uma_vista_grande_demais_nao_deixa_a_indireta_indisponivel_para_sempre` (S7; confere também que a memória dos alvos foi solta) |

**Menores.** **M1**: um redesenho que não muda a vista (clicar para selecionar, trocar de ferramenta, abrir um painel) deixa de derrubar a câmera "parada": o relógio (`RelogioDaParada`, no app, com o tempo como parâmetro) só marca movimento quando a câmera, o tamanho ou a versão da cena mudam, ou quando uma opção que muda a imagem é mexida (hora, norte, compatibilidade, botão); sem o "pisca" de ~10 % de brilho por clique. **M3**: o estado sai igual às amostras (acima). **M4**: aviso, uma vez, quando a cena tem mais luzes que a tabela guarda (1024: só as mais intensas contam, na fase A e na luz indireta) e contando só as luzes válidas, que são as que entram na tabela (o aviso de "a GPU cortou luzes" era código morto, porque `preparar_com_limiar` já corta em 1024, e virou uma asserção de compilação mais um `debug_assert`; o app imprime o aviso no terminal, ver a segunda revisão). **M7**: o `ReconstrutorDaBvh` só é criado quando a luz indireta é usada; o `std::mem::take` por quadro deixou de alocar (a estrutura vazia não tem `Arc` nem thread).

**Anotadas, não feitas** (decisão: ficam para o B3):
- **M2**: a transição P2 é por **amostras** (`min(1, amostras/8)`), não por tempo: numa placa rápida as 8 amostras chegam em 2 quadros e a mistura dura pouco. O brief sugeria "ou ~0,3 s"; medir em placa de verdade antes de trocar.
- **M5**: memória parada. No modo de compatibilidade, com o compute recusado ou com a falta de espaço a BVH e os alvos podem ficar alocados; a parte dos alvos e do acumulador foi corrigida em A6 e, com um pipeline recusado (`falha_do_dispositivo`) ou no modo de compatibilidade, a cena (o `Arc`), os níveis, a BVH, as fontes, os alvos e o acumulador são soltos (N2 da segunda revisão, `soltar_a_cena`; o `caminho`, os pipelines e a `falha_permanente` ficam). A BVH deixa de ser refeita a cada volta ao Realista quando o `CaminhoGpu` foi recusado, porque essa recusa vale enquanto o renderizador viver (N3). Falta: a exportação de imagem (outro `Renderizador`, mesma placa) não desconta a memória que a indireta da vista segura (`memoria_estimada_completa` põe `indireta: 0`) e (a BVH já não fica alocada no modo de compatibilidade).
- **M6**: no modo G-buffer o raio sai de `s.p + s.n * vies0` com a **normal perturbada** (relevo): em ângulos rasantes a origem pode ficar do lado errado da face geométrica (auto-interseção ou vazamento). Usar a normal geométrica para o viés fica para o B3.
- **A2, parte medida**: o custo por passada ainda vem de `on_submitted_work_done` (pode medir latência, não só o custo de GPU); com `TIMESTAMP_QUERY`, quando houver, a medida fica exata. **A segunda revisão mostrou que isto é mais que uma imprecisão (N1): é pendência obrigatória do B3, ver a seção "Segunda revisão do PR 42".**

**A luz indireta continua desligada por padrão (M8).** O brief pedia ligada quando há compute. A recomendação da revisão é manter desligada até haver medida em placa de verdade (tempo por quadro e compilação do pipeline no FXC), e foi o que ficou: `OpcoesRealista::luz_indireta = false`. Ligar é uma linha e uma decisão do Felipe.

**Testes que faltavam (A7).** As mutações que sobreviviam na revisão (composição sem `ceu_visivel`, sem o albedo ou sem a mistura; ponto do G-buffer sem o `desloc`; emissão ignorada; amostra inválida não contada; chave sem as luzes; vidro não redesenhado; normal do G-buffer não virada; reinício sem reenviar as fontes) agora reprovam. Os testes novos:
- `a_composicao_confere_pixel_a_pixel_com_a_referencia_da_cpu`: a cozinha (sem o vidro do forno, que é desenhado por cima da composição), com 1 amostra (peso 1/8) e no teto (peso 1); a referência `mistura(A, B + exposição · (ceu_visivel + indireta) · albedo, peso)` sai dos caches A e B, do G-buffer e do acumulador lidos da GPU (`ler_composicao_da_indireta`), com a exposição e o peso calculados das **opções e das amostras**; cada termo pesa em mais de 10 % dos pixels (o teste prova que o termo faltando mudaria a imagem).
- `o_gbuffer_com_a_origem_da_vista_longe_da_origem_da_bvh_confere_com_a_cpu`: a origem da vista a mais de 2 m da origem da BVH; indireta demodulada × albedo do G-buffer contra a CPU (raio da câmera), por blocos de 8 × 8: 130 de 130 a menos de 10 % (o pior, 6 %).
- `o_gbuffer_sintetico_confere_com_a_cpu_com_a_origem_da_vista_longe_e_a_normal_de_costas`: um G-buffer de plano horizontal montado à mão, contra `amostrar_ponto` da CPU, com a normal para cima e de costas.
- Cena com **emissão** (`cornell_com_cubo_emissivo`) na comparação estatística GPU × CPU e com emissão **infinita** para o contador de amostras inválidas (a GPU conta as mesmas 9101 da CPU).
- `o_vidro_e_redesenhado_por_cima_da_imagem_composta` (`cornell_com_cubo_de_vidro`), `trocar_as_luzes_parado_reinicia_...` e `trocar_a_hora_do_sol_parado_reinicia_...` (acumuladores iguais aos de um renderizador novo), e a máquina de estados do app (`RelogioDaParada`, 4 testes).

**Mutações da revisão (49, rodadas com `mutacoes_pr42.py` num checkout limpo).**
- **Mortas (40)**: W1–W9, W12, W15–W17, W19, W21–W25, C1–C6, S1–S3, R1–R5, R7, R8, N1, N4, N7, mais W10 e W11 (testes novos: cubo de vidro do avesso e triângulos só de cor) e R5 (a chave com as luzes; o teste troca a temperatura de uma luz, que não mexe na contagem, e depois tira uma). Das pedidas: C6, C2, C3, W24, W6, W15, R5, N1, N4 e N7 **morreram**.
- **Equivalentes (sem efeito observável)**: W13, W14, W18 (apontados como tais na revisão); R6 e N6 (zerar a chave quando a BVH chega: `tratar_bvh` já a zera ao ver a cena nova, três guardas redundantes). **N2 (zerar a chave em `soltar_alvos` e na criação do acumulador) NÃO é equivalente** (a primeira versão desta frase estava errada): a chave decide também se os caches A e B e o G-buffer, que voltam como texturas novas e em branco, são redesenhados. Caminho: vista pequena, vista grande demais (sai antes de calcular a chave), vista pequena de novo: a chave é igual e os caches ficam vazios (a imagem saiu a 68/255 da de um renderizador novo). Mata a mutação `voltar_do_tamanho_grande_demais_da_a_imagem_de_um_renderizador_novo`.
- **Vivas e não cobertas**: W20 (viés relativo pequeno), N3 (G-buffer sem o relevo) e N5 (G-buffer sem o metal liso do espelho não planar): o G-buffer sintético não tem normal map nem metal liso. Ficam como pendência do B3.

## Segunda revisão do PR 42 (parecer "mesclar" com achados menores)

Cabeça revisada: `79f3ccc`. Os achados N2 a N7 foram corrigidos; o N1 é **pendência obrigatória do B3** (abaixo).

| id | achado | correção | teste |
|---|---|---|---|
| **N7** | duas mutações não equivalentes sobreviviam: A1a (sem a 2ª decisão: depois de completar, um redesenho sem mudança deixava `Acumulando { 0/8 }` e pedia quadro sem parar) e N2b (sem zerar a chave ao soltar os alvos: imagem errada ao voltar de uma vista grande demais) | as sondas P4 e P5 viraram testes; a frase da spec que chamava N2b de equivalente foi corrigida (acima) | `redesenhar_sem_mudar_nada_depois_de_completar_continua_completa` (reprova com A1a), `voltar_do_tamanho_grande_demais_da_a_imagem_de_um_renderizador_novo` (reprova com N2b) |
| **N2** | o `Arc` da cena (correção do A3) ficava retido quando `tratar_bvh` não roda (compatibilidade, compute recusado) | ao decidir `Indisponivel` por falta de compute, compatibilidade ou recusa do dispositivo, `soltar_a_cena` solta a cena, os níveis, a BVH, as fontes, os alvos e o acumulador e cancela a montagem; `caminho`, pipelines e `falha_permanente` ficam; `falha_do_dispositivo` usa o mesmo caminho | `no_modo_de_compatibilidade_a_cena_velha_nao_fica_retida` (uma `Weak` da cena velha; memória da indireta 0; volta a acumular ao desligar a compatibilidade; reprova sem o `soltar_a_cena`) |
| **N3** | `liberar` (a cada quadro fora do Realista) apagava `falha_permanente`, mas o `CaminhoGpu` recusado ficava: cada volta ao Realista remontava a BVH na CPU (pico de ~0,85 GiB nas cenas grandes) e a enviava à GPU para cair na mesma recusa | `recusa_do_dispositivo`: um `caminho` com `Err` conta como recusa permanente e `tratar_bvh` nem roda; a documentação de `falha_permanente` agora diz que só os pipelines do G-buffer e da composição são tentados outra vez (desligar e ligar), e que o `CaminhoGpu` recusado não é recriado enquanto o renderizador viver | unitário `o_oom_conta_como_nao_cabe_e_a_recusa_do_caminho_vale_para_sempre` (não dá para provocar o `Err` do caminho no lavapipe) |
| **N4** | os avisos não chegavam ao usuário; o aviso de luzes cortadas na GPU era código morto; a contagem de luzes era feita sobre a lista crua | o app imprime (`eprintln!`) cada aviso novo de `avisos_realista()` uma vez (`indireta_ui::avisos_novos`); o botão mostra o motivo de "indisponível" se ele tiver até 40 caracteres; a contagem é só de luzes **válidas** (as que entram na tabela); o aviso morto virou asserção (`LUZES_MAXIMAS_NA_GPU >= MAX_LUZES` em tempo de compilação) e `debug_assert` | `cada_aviso_do_realista_sai_uma_vez`, `o_texto_do_botao_acompanha_o_estado` (app), `mais_de_1024_luzes_dao_um_aviso_uma_vez` |
| **N5** | BVH recusada por `OutOfMemory` ia direto a "indisponível", sem tentar os níveis (justo na placa integrada com pouca memória) | `ErroDeEnvio::e_falta_de_memoria` (o `Recusado` que vem do escopo de memória) é tratado como `NaoCabe`: uma tentativa com os níveis | unitário acima (o OOM real não é provocável no lavapipe) |
| **N6** | contagens velhas na spec | corrigidas (`indireta_gpu` 21, `indireta_vista_gpu` 21, números do fim) | — |

**N1 (MÉDIO) — pendência obrigatória do B3, antes de ligar a luz indireta por padrão (M8): o orçamento por quadro tem de ser medido por consulta de tempo (`TIMESTAMP_QUERY`) ou por tempo de parede, e medido em placa de verdade.** Raciocínio do parecer: a medida de hoje (`indireta/gpu.rs`: `Instant` no `submit`, `elapsed` em `on_submitted_work_done`) é **latência**, não custo de GPU. O wgpu-core só chama o callback num `submit`/`poll` **depois** de a GPU terminar, e o renderizador não faz `poll`. Numa placa de verdade, se a passada custa mais que o intervalo entre o compute e o último `submit` do mesmo quadro (o da interface do Slint, 1 a 2 ms depois), o callback só roda no quadro seguinte, e a "duração" medida é ~16,7 ms ÷ n. Com n = 1, `cabem = floor(30 / 16,7) = 1` e o lote nunca sai de 1: **60 amostras por segundo seja qual for a placa**. A simulação do revisor (`simula_orcamento.py`, a política de `79f3ccc` e esse modelo de callback) dá, a 60 Hz e com passadas reais de 5, 10 e 14 ms, 1 passada por quadro (o orçamento permitiria 6, 3 e 2); só abaixo de ~2 ms o lote cresce. No lavapipe isso não aparece (a CPU termina antes do `submit` seguinte; lotes de 4 a 7 a 96 × 72), por isso os testes passam. É desempenho, não imagem errada, e é exatamente a faixa da placa integrada (UHD 620 a 1080p) que decide o M8. **Correção a fazer no B3**: pedir `Features::TIMESTAMP_QUERY` na abertura quando o adaptador tem e medir com `timestamp_writes` no passe de compute; sem a feature, tratar a medida do callback como **limite superior** (se `n × medida ≈ intervalo entre quadros`, deixar o lote crescer enquanto o tempo de parede do quadro ficar abaixo do orçamento e reduzir à metade quando passar). **Não implementado agora**, de propósito: sem placa de verdade não há como validar a política; implementá-la às cegas trocaria um defeito conhecido por outro. Por isso a opção continua desligada por padrão.

## Medidas (lavapipe, CPU de 4 núcleos; **não há placa de verdade neste ambiente**)

`bancada_indireta --gpu --medir-taxa`, caminho de luz no modo do raio da câmera:

| cena | CPU (4 fios) 540p | GPU (lavapipe) 540p | CPU 1080p | GPU 1080p |
|---|---|---|---|---|
| cozinha | 2,51 Mamostras/s | 2,26 | 2,50 | 2,26 |
| cornell | 2,48 | 2,19 | 2,46 | 2,25 |
| apartamento (2,8 M triângulos) | 1,20 | 0,77 | 1,21 | 0,77 |

O lavapipe é a própria CPU emulando a GPU, então a taxa serve só para ver que o compute **funciona e escala**; a velocidade real numa placa **não foi medida** (pendência para o Felipe: rodar `bancada_indireta --gpu` numa Intel UHD 620 e numa dedicada). Os PNG do compute (`*-gpu-indireta.png`, `*-gpu-ceu-visivel.png`) ficam iguais aos da CPU a olho nu (cozinha, cornell, apartamento a 480 × 270, 64 amostras, 0 amostras inválidas).

**P2: o brilho da cozinha** (10 h, EV 12,5, `intensidade_ceu` 0,35, 64 amostras, 160 × 120): luminância média **0,4455 na fase A** e **0,4911 com a luz indireta**, razão **1,10** (+10 %). **A exposição padrão não foi mexida**; o número fica registrado. A mistura no tempo (`min(1, amostras/8)`) evita o salto.

## Testes

- `vista3d` (unitários; contagem exata no fim, após o PR 42): abertura e decisão de limites (5), `planejar_bindings` e o tamanho do uniforme (5), `decidir`, `se_nao_couber`, `peso_da_mistura`, `passadas_do_quadro` (5); `app`: texto do botão e `configuracao_de` (3).
- `tests/abertura_gpu.rs` (2): o dispositivo abre com compute e os limites negociados.
- `tests/indireta_gpu.rs` (21, GPU × CPU): hash **bit a bit** (mais de 100 mil entradas); base e direções com `-0.0`; céu bilinear; travessia nos raios hostis (cozinha, cornell) dentro de 8 ulp + 3e-4; divisão em 2 bindings **idêntica** ao inteiro (travessia e imagem); recusa com limite minúsculo; imagem GPU × CPU por blocos de 8 × 8 com o ruído medido (cozinha, cozinha à noite, cornell); determinismo e continuação (2 + 2 amostras = 4); `zerar`.
- `tests/indireta_vista_gpu.rs` (21, de ponta a ponta no `Renderizador`): em movimento a imagem é a da fase A byte a byte; parada acumula até o teto, é determinística (duas execuções) e depois do teto não muda; mexer na câmera reinicia, sem mexer continua, em movimento não avança; com a luz indireta `intensidade_ceu` **não muda a imagem** (os dois termos de ambiente saíram; na fase A muda); o espelho planar fica como na fase A; o G-buffer dá o mesmo ponto que o raio da câmera (a razão acumulador da CPU / da GPU é o albedo, constante na parede branca); brilho da cozinha e memória.
- **Mutações** (o teste reprova sem a função): normal do G-buffer trocada (pega o teste do G-buffer); NEE sem 1/p (só o cenário da cozinha à noite pega); 4 de 7 mutações da travessia pegas, 3 sobreviventes equivalentes no lavapipe.
- Números: `cargo test --workspace --locked --exclude leitor_dwg`: **3650 passam, 0 falham, 24 ignorados** (com `--test-threads=1` e `AXIORDOS_EXIGIR_GPU=1`); `vista3d` com `WGPU_BACKEND=gl`: **503 passam, 0 falham, 9 ignorados**; `cargo fmt --all --check` e `cargo clippy --workspace --all-targets --locked -- -D warnings` limpos; `cargo check --target x86_64-pc-windows-gnu` passa para `vista3d` (com a bancada) e `app`. Os testes de GPU avisam e passam sem adaptador com compute (`AXIORDOS_EXIGIR_GPU=1` os torna falha). No backend GL do lavapipe alguns bytes (menos de 0,1 %) saem 1 diferentes no teste de `intensidade_ceu`; o teste tolera isso só nesse caso (no Vulkan é exato).

## O que ficou de fora e pendências (B3 a B5)

- **B3**: cor média das texturas no rebatimento (hoje a `cor_base`), conservação de energia (o difuso sem `(1 − F)`), teto de brilho padrão para `k ≥ 2`; **vidro**: a luz indireta que passa por ele (hoje o vidro é o da fase A, redesenhado por cima, e a superfície atrás recebe a luz indireta sem a transmissão); **P3, reservatório com visibilidade**: a escolha da luz ainda não vê a oclusão (sem viés, mas com ruído onde as luzes fortes estão ocultas); o reservatório com um raio de sombra por candidato fica para o B3.
- **B4**: remoção de ruído (OIDN). **B5**: exportação em blocos (o índice do pixel é o da imagem inteira) e a imagem final com luz indireta.
- **N1 (obrigatório antes do M8)**: orçamento por quadro medido por `TIMESTAMP_QUERY` ou por tempo de parede, medido em placa de verdade (seção "Segunda revisão do PR 42").
- **Sem medida em placa de verdade**: as taxas acima são do lavapipe. O orçamento de 30 ms por quadro é adaptativo, mas o custo de uma amostra a 1080p numa Intel UHD 620 é desconhecido.
- **Reinício custa 3 passadas de desenho** (fase A, fase A sem ambiente, G-buffer) no quadro em que a câmera para; sombras e GTAO são feitos uma vez. Não há reuso entre reinícios próximos.
- **A BVH é pedida com a cena inteira** e só cai para os níveis se não couber; não há teste de GPU com limite pequeno **no renderizador** (a recusa é testada em `planejar_bindings` e em `BvhNaGpu::enviar`, e a decisão em `decidir` e `se_nao_couber`).
- **Fragmentos de storage na composição**: a composição lê o acumulador em um fragment shader (1 buffer de armazenamento no estágio de fragmento); `limites_servem_a_indireta` já exige isso.

# B3a: o orçamento da luz indireta medido de verdade (N1), a bancada para a placa real, a mistura no tempo (M2) e a memória da exportação (M5)

O B3a **não liga a luz indireta por padrão** (a opção continua desligada) e não mexe na imagem acumulada: muda **como o lote de passadas por quadro é escolhido**, como isso é medido e diagnosticado, e entrega a ferramenta para medir numa placa de verdade. O que ficou para o B3b (cor média das texturas, conservação de energia, teto de brilho, vidro com luz indireta, reservatório de luzes, M6, N3/N5) **não foi tocado**.

**Estado do N1: implementado; medida em placa real pendente (Felipe).** Nenhum número de placa de verdade existe ainda: os de baixo são do lavapipe (CPU emulando GPU) e só provam que o mecanismo funciona.

## O que o B3a faz

- **N1, medida de custo de verdade** (`indireta/medidor.rs`, `indireta/orcamento.rs`): com `TIMESTAMP_QUERY` o passe de compute escreve o começo e o fim num `QuerySet` (`timestamp_writes`, só as bordas do passe, sem `INSIDE_PASSES`); o resultado é resolvido (`resolve_query_set`), copiado a um buffer `MAP_READ` e lido por `map_async` **sem `poll(Wait)` no caminho da vista**: o callback só marca o espaço (4 espaços em anel, passo de 256 bytes por causa de `QUERY_RESOLVE_BUFFER_ALIGNMENT`) e um `coletar()` posterior, sem bloquear, converte com `get_timestamp_period`. O custo por passada é o da GPU dividido pelas passadas do comando (divisão inteira, nunca zera uma medida válida). Os dispositivos já nascem com tudo o que o adaptador oferece (`features_do_slint`), então não foi preciso mexer na abertura.
- **Sem a feature** (ou com o medidor fora de uso): o callback de `on_submitted_work_done` vale só como **limite superior** (é latência, ver N1 acima) e a política passa a olhar o **tempo de parede entre quadros** (`parede_do_quadro`).
- **Política do lote** (`escolher_lote`, função pura): com timestamp, `lote = min(30 ms ÷ custo, 2 × lote anterior, teto, 64)`. Sem timestamp: regra **proporcional** à parede (orçamento de parede de 33,3 ms; abaixo de 18 ms de intervalo não há informação, o lote só cresce até o dobro; acima, corta na proporção do excesso), com o callback como **piso seguro**. Mínimo 1, máximo 64.
- **Origem da medida registrada** (`OrigemDaMedida`: timestamp, parede, callback, sem medida) e **diagnóstico discreto** (`DiagnosticoDaIndireta`): ms de GPU por passada (exato com timestamp; com as outras origens vale como "até"), passadas do último quadro e amostras por segundo (média móvel). No app, um rótulo pequeno na vista Realista (`realista-diagnostico`) e, no terminal, a variável `AXIORDOS_DIAGNOSTICO_INDIRETA=1` imprime a linha uma vez por segundo.
- **Nunca entra em pânico**: o comando com `timestamp_writes` roda dentro de escopos de erro (validação, interno, memória); se a placa recusar, o comando vira `Err`, o medidor sai de uso **de vez** (`timestamp_recusado`) e a vista segue acumulando pela parede. Falha ao criar o `QuerySet` ou os buffers: o medidor não existe e o caminho cai no callback.
- **M2, mistura no tempo**: o peso da fase A para a luz indireta é `min(amostras ÷ 8, tempo ÷ 300 ms)` (`peso_da_mistura`, pura): a transição dura **o que for mais longo, as 8 amostras ou ~0,3 s**. Com a câmera parando e o lote crescendo (6 passadas por quadro), as 8 amostras viravam 2 quadros e o salto de brilho (+10 % na cozinha) aparecia de uma vez. O estado só vira `Completa` quando `mistura_terminou` (as amostras e o tempo, **ou** o teto, se ele for menor que 8).
- **M5**: a exportação de imagem desconta a memória que a luz indireta **da vista** segura (`ConteudoDaCena.indireta_da_vista`), pois as duas vivem na mesma GPU.
- **Bancada para a placa real** (`examples/bancada_indireta.rs --placa-real`, código em `examples/bancada_indireta/placa.rs`): abre o dispositivo como o programa abre (sem janela), registra adaptador, backend, driver, limites e features, mede a **compilação do pipeline** (fria e a segunda vez; no DX12 é o FXC) e roda **cozinha** e **apartamento** a **1920 × 1080** com o G-buffer da vista, por um laço de 60 Hz simulado no próprio `Renderizador` (no máximo 2 quadros em voo): tempo de parede por quadro, lote, amostras por segundo, ms até 64 e até 1024 amostras, **com e sem** a consulta de tempo. Argumentos: `--backend dx12|vulkan`, `--adaptador`, `--hz`, `--limite-s`, `--relatorio`, `--largura`/`--altura`, `--cena`, `--pausa`. Grava um `.txt` para colar, no formato do relatório da bancada da Intel UHD (`relatorio-bancada-intel-uhd-2026-12-05.txt`).

## Decisões técnicas e por quê

| decisão | por quê |
|---|---|
| a medida por timestamp **manda** sempre que existe | é o único valor que é custo de GPU e não latência; callback e parede só valem sem ele |
| lote ≤ 2 × o anterior | uma medida errada (ou o primeiro quadro, sem medida) não pode estourar um quadro inteiro |
| regra **proporcional** à parede, não "+1 / metade" | a regra de +1 e metade oscila e nunca assenta; a proporcional converge sozinha (a 60 Hz e a 144 Hz, nos testes) |
| parede só vale como o intervalo do quadro **seguinte** | o intervalo medido é do quadro anterior; o lote do quadro atual já foi decidido |
| `PAREDE_VELHA_MS` = 2000 | com 500 ms a bancada descartava quadros lentos legítimos (a origem caía para "callback") |
| `mistura_terminou` aceita `amostras ≥ teto` | com teto < 8 o peso nunca chegaria a 1 e o laço de redesenho não terminava (`mais_de_1024_luzes_dao_um_aviso_uma_vez` travou assim) |
| estado do timestamp e do tempo fixo da mistura guardados no `Renderizador` e reaplicados a cada quadro | os ganchos de teste eram ignorados antes do primeiro quadro Realista |
| recusa da consulta de tempo é permanente | repetir um comando que a placa já recusou só repetiria o erro; a parede basta |

## Medidas (lavapipe, 4 núcleos; **não há placa de verdade neste ambiente**)

**Reprodução do cenário do revisor** (60 Hz, passadas reais de 5, 10 e 14 ms, modelo de callback do `simula_orcamento.py` portado a Rust em `orcamento.rs`): a política antiga fica **presa em 1** (`a_60_hz_sem_a_parede_o_lote_fica_preso_em_1_como_na_revisao`); a nova converge a **6, 3 e 2** (`a_60_hz_com_a_parede_o_lote_chega_a_6_3_e_2`), e também a 144 Hz com passadas baratas.

**Bancada, lavapipe/Vulkan** (`bancada_indireta --placa-real`, 4 núcleos, a CPU compartilhada entre o compute e o desenho: **só mostra que o mecanismo funciona**, não é a velocidade de uma placa):

| cena e quadro | custo por passada (timestamp, mediana) | lote (regime) | amostras/s | até 64 | até 1024 |
|---|---|---|---|---|---|
| cozinha 160 × 90 | 8,1 ms | 3 (com timestamp); 2 (só parede) | 87 (com); 69 (só parede) | 0,84 s; 1,0 s | 11,8 s; 14,9 s |
| cozinha 320 × 180 | 25,8 ms | 1 (os dois) | 26; 27 | 2,3 s; 2,6 s | 39,4 s; 37,8 s |
| cozinha 1920 × 1080 | 820 ms | 1 (os dois) | 1,1 | não chegou (40 s) | não chegou |
| apartamento 480 × 270 | 162 ms | 1 (os dois) | 2,3 | 28,6 s | não chegou (45 s) |

- A **compilação do pipeline** do caminho de luz foi de 110 a 160 ms no lavapipe (a segunda vez igual: sem cache de driver). No DX12 o FXC pode demorar muito mais; é um dos números que a bancada pede ao Felipe.
- Com timestamp, a medida é o custo de verdade da passada (o relatório mostra o timestamp coerente com o callback e a parede, ex.: 8 ms por passada a 160 × 90 e lote 3). Sem timestamp o lote chega perto (2 a 3) pela parede, sem passar do orçamento.
- No apartamento (lavapipe) o tempo de CPU de cada quadro (~415 ms) é bem maior que o do compute (~162 ms): ~250 ms por quadro ficam em outra parte do desenho que não foi investigada. **Provavelmente é o lavapipe** (rasterizador em CPU para os 2,8 M de triângulos), mas não está provado; numa placa de verdade a bancada mostrará se há outro custo por quadro além do compute.

## Testes

- **Unitários** (`orcamento.rs`, `medidor.rs`, `indireta_vista.rs`): `escolher_lote` com timestamp, só com callback e só com parede; medida sem sentido não conta; o timestamp manda sobre parede e callback; o teto; **o cenário do revisor a 60 Hz (preso em 1 sem a parede; 6/3/2 com ela)** e a 144 Hz; o lote cresce no máximo o dobro; `peso_da_mistura` e `mistura_terminou` (inclusive teto < 8); `mediana` e `percentil`; o diagnóstico diz a origem; a conversão dos carimbos em ns por passada (inclusive carimbos sem sentido).
- **GPU** (`indireta_gpu.rs`): o timestamp mede o custo de **uma** passada e não o do lote; a medida só chega depois e sem bloquear, e comandos demais ficam sem medida; desligado o timestamp não há medida e o callback segue valendo; **a placa recusa o timestamp: o comando vira erro, o medidor sai de uso e nada entra em pânico**; dispositivo sem `TIMESTAMP_QUERY`: só o callback.
- **Vista de ponta a ponta** (`indireta_vista_gpu.rs`): a vista mede por timestamp e diz a origem (lote igual a `min(cabem, 2 × anterior)` quadro a quadro); sem timestamp se guia pela parede e cresce no máximo o dobro; a mistura com a fase A só termina com as amostras **e** o tempo (tempo fixado no teste); recusa na vista: segue acumulando pela parede.
- **M5**: `o_resumo_da_exportacao_desconta_a_indireta_que_a_vista_segura` e `a_exportacao_desconta_a_memoria_que_a_indireta_da_vista_segura`.
- **App**: `o_rotulo_de_diagnostico_so_aparece_acumulando_e_com_medida` e `o_diagnostico_no_terminal_so_liga_pela_variavel_e_sai_uma_vez_por_segundo`.
- Números finais e comandos: ver o relatório do PR (fmt, clippy `-D warnings`, `vista3d` com `AXIORDOS_EXIGIR_GPU=1`, workspace sem `leitor_dwg`).

## Pendências

- **Medida em placa real (Felipe)**: rodar `rodar-bancada-indireta.bat` (DX12 e Vulkan) na Intel UHD 620 e numa dedicada e mandar os `.txt`. Com eles se decide o M8 (ligar a luz indireta por padrão) e se o orçamento de 30 ms de GPU / 33,3 ms de parede serve. **A luz indireta continua desligada por padrão.**
- Verificar se o timestamp funciona no **DX12** (o `get_timestamp_period` e o `resolve_query_set` no D3D12 são código do wgpu, não testados aqui) e quanto custa o FXC no pipeline do caminho de luz.
- Investigar o custo de CPU por quadro do apartamento fora do compute (acima).
- **Fora de escopo (B3b)**: cor média da textura no rebatimento, conservação de energia, teto de brilho para `k ≥ 2`, vidro com luz indireta, reservatório de luzes com visibilidade, M6, N3 e N5 (itens acima desta seção).
