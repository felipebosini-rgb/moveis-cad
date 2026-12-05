# Render Realista: luz indireta (fase B, PR B1: BVH e caminho de luz de referência na CPU)

Origem: o plano da fase B do render próprio ("Realista fiel"). O B1 entrega a **base** da luz indireta, sem tela e sem GPU: uma BVH da mesma malha que o Realista desenha e um caminho de luz de **referência na CPU**, com testes físicos. Os PRs seguintes (B2: compute em WGSL; B3: materiais e texturas; B4: remoção de ruído com OIDN; B5: exportação) **não** foram feitos aqui. Estado: implementado na branch `claude/project-thread-mba2ff`, para revisão.

## O que faz

O módulo `vista3d::realista::indireta` (`crates/vista3d/src/realista/indireta/`) tem:

- **`bvh`**: monta a BVH com a biblioteca `obvhs` (versão 0.4.0) a partir da `CenaVista` que o Realista desenha, converte-a no **layout plano** que o B2 sobe para a GPU e a percorre na CPU com uma pilha (a travessia que o WGSL repetirá). Reconstrução **cancelável** numa thread (`ReconstrutorDaBvh`, padrão do PR 37) e uma função síncrona (`montar`, `montar_cancelavel`).
- **`ambiente`**: sol, céu e luzes artificiais, das mesmas `OpcoesRealista` da fase A e **nas mesmas unidades** (lux, cd/m², tabela de luzes de 4 vetores).
- **`amostragem`**: o sorteio por hash de `(pixel, amostra, rebatimento, dimensão)` e as transformações de número em direção.
- **`caminho`**: o caminho de luz (raio da câmera, amostragem por cosseno e GGX, luz direta explícita no sol, no céu e nas luzes, até 3 rebatimentos por padrão, roleta russa a partir do 2º).
- **`acumulador`**: acumulação progressiva (por passadas de 1 amostra em todos os pixels), em várias threads por faixas de linhas, cancelável, e a gravação de PNG com a exposição e o AgX de `tom.rs`.

A saída principal é a radiância **indireta** (linear, HDR, `f32` RGB, cd/m², **sem exposição**) do ponto visível: a luz que chega a ele depois de bater em pelo menos uma outra superfície, vezes a BRDF dele. A imagem final do render completo será `direta (fase A) + indireta`. Para inspeção existe também a imagem "direta + indireta" **só da CPU** (`OpcoesCaminho::com_direta`), sem sombras em cascata nem GTAO.

Unidades: milímetros, eixo Z para cima.

## Como usar

```rust
let bvh = montar(&cena, niveis_opt, &OpcoesBvh::default())?;       // síncrono
let fontes = FontesDeLuz::de_opcoes(&opcoes_realista, bvh.origem, 128);
let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &camera, largura, altura, OpcoesCaminho::default())?;
let mut acc = Acumulador::novo(largura, altura, false);
acumular(&ctx, &mut acc, 64, 0 /* 0 = todos os núcleos */, &|| cancelado());
let hdr = acc.imagem_indireta();                                    // média: cd/m²
gravar_png(caminho, largura, altura, &hdr, opcoes_realista.exposicao_ev)?;
```

- `acumular(ctx, acc, n, fios, parar)` soma até `n` amostras por pixel, pode ser chamada de novo para continuar (o resultado é o mesmo que o de uma só vez) e devolve quantas **completou**. `parar` é conferido a cada faixa; a passada em curso, se interrompida, é **descartada** (o acumulador fica sempre com um número inteiro de amostras e continua válido).
- `ReconstrutorDaBvh`: uma thread, um pedido por vez; um pedido novo substitui o que espera e uma época atômica faz a montagem em curso ser descartada ao terminar (como a geração de níveis do PR 37).
- `ctx.amostrar_ponto(...)` mede a luz em um ponto qualquer da cena (usado pelos testes físicos e pela bancada).
- Bancada: `cargo run --release -p vista3d --example bancada_indireta -- --cena todas --medir-taxa --salvar PASTA` (opções no cabeçalho do arquivo: `--cena cozinha|cornell|apartamento|todas`, `--largura`, `--altura`, `--amostras`, `--fios`, `--qualidade-bvh rapida|media|lenta`, `--folha N`, `--triangulos-total N`, `--imagem-apartamento`, `--ev`). Imprime o tempo e a memória da BVH, o pico de memória do processo (`VmHWM`, Linux) e as amostras por segundo.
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
- **Luz direta explícita (NEE)** em cada ponto do caminho: o sol (ponto sorteado no disco, com raio de sombra), o céu (por sorteio da direção do rebatimento; o céu visto de frente do ponto visível é da fase A, **não entra** na indireta) e uma luz artificial escolhida com probabilidade proporcional à contribuição estimada (pontual, spot e fita com as fórmulas, o alcance suave e o cone da fase A). Emissão de material ilumina por sorteio (não vira luz de área).
- **Até 3 rebatimentos** (`OpcoesCaminho::rebatimentos`, 1 a 8), **roleta russa a partir do 2º** (`q = min(1, maior canal do peso)`, peso dividido por `q`: sem viés). Um raio a mais depois do último só confere o céu. Estimador não enviesado de caminhos de até `rebatimentos + 1` segmentos: a luz de ordem maior é **cortada** (energia a menos, nunca a mais).
- **Céu em tabela equirretangular** de 512 x 256, assada como a da fase A (Preetham ou HDR, giro e corte de brilho do ambiente), multiplicada por `intensidade_ceu`. O B2 lê a mesma tabela; a CPU a amostra com a mesma conta. As luzes artificiais usam a tabela de 4 vetores que a fase A já sobe para a GPU (`LuzesPreparadas::texels`), com as posições relativas à origem da BVH.
- **Determinismo.** Todo número sorteado vem de um PCG de 32 bits encadeado em quatro passadas sobre `(pixel, amostra, rebatimento, dimensão)` (`amostragem::aleatorio`). O resultado de um pixel não depende de mais nada: é **idêntico com 1 ou N threads**, repetido, e continuando a acumulação. Os valores do hash estão fixados em teste (conferidos em Python independente) para o WGSL repetir a conta bit a bit.
- **Cancelamento consistente.** Cada passada escreve num buffer de rascunho que só é somado ao acumulador se a passada termina. O `obvhs` não é interrompível por dentro (a árvore de 2,8 milhões de triângulos leva ~2 s): por isso o `ReconstrutorDaBvh` roda **uma só thread** por vez e descarta o resultado vencido.
- **Texturas.** Vale a `cor_base` (a cor de reserva que a fase A guarda como média da textura nos exemplos). A cor média real por textura é do B3.

## Medidas

CPU de 4 núcleos, `--release`, `CARGO_INCREMENTAL=0`, qualidade de BVH `Media`, 4 triângulos por folha, `bancada_indireta --cena todas --medir-taxa`.

**BVH**

| cena | triângulos na BVH | tempo (conversão + árvore) | nós (folhas) | profundidade | buffers planos | pico de memória do processo |
|---|---|---|---|---|---|---|
| cozinha de teste | 1488 (+12 de vidro fora) | < 10 ms | 983 (492) | 22 | 0,1 MiB (69,5 B/triângulo) | 89 MiB (a cena: 88 MiB) |
| caixa de Cornell | 84 | < 10 ms | 59 (30) | 9 | < 0,1 MiB | 113 MiB (a cena: 113 MiB) |
| apartamento | 2.777.268 | 2,37 s (0,10 s + 2,08 s do `obvhs`) | 1.819.933 (909.967) | 46 | **182,7 MiB** (nós 55,5 + triângulos 127,1; 69,0 B/triângulo) | 863 MiB (a cena inteira, sem BVH: 96 MiB; depois da montagem 315 MiB) |

O pico de 863 MiB é do `obvhs` durante a construção (listas intermediárias do PLOC); depois dela ficam só os 182,7 MiB dos buffers planos e a cena. É a memória da **CPU**; no B2 os 182,7 MiB sobem para a GPU, fora do orçamento atual do Realista (a conferir lá).

**Caminho de luz da CPU** (4 threads, 3 rebatimentos, BRDF completa, sem a luz direta da CPU):

| cena | 960 x 540 (540p) | 1920 x 1080 (1080p) |
|---|---|---|
| cozinha | 2,29 Mamostras/s = **4,4 amostras por pixel por segundo** | 2,57 Mamostras/s = **1,24 amostras por pixel por segundo** |
| Cornell | 2,53 Mamostras/s (4,9 spp/s) | 2,60 Mamostras/s (1,25 spp/s) |
| apartamento (2,8 M triângulos, sem níveis) | 1,18 Mamostras/s (2,3 spp/s) | 1,14 Mamostras/s (0,55 spp/s) |

Ou seja, 64 amostras por pixel a 540p levam ~15 s na cozinha: a CPU serve de **referência e de reserva**, não de caminho interativo.

## Testes (e se reprovam sem a função)

23 testes unitários em `realista/indireta/` e 12 de integração (+1 ignorado, que grava PNG) em `crates/vista3d/tests/indireta.rs`. As conferências físicas usam a cozinha de teste, uma caixa de Cornell (`vista3d::exemplos::cornell_de_teste`, nova) e cômodos fechados e ao ar livre montados no teste.

- **BVH = força bruta**: raios aleatórios (3000 na cozinha, com `Rapida` e `Media`; 1500 num apartamento reduzido), a grade de pixels da câmera da cozinha, a qualidade `Lenta` (triângulos divididos); `ocluido` concorda com `interseccao`. Raios paralelos aos eixos e com origem dentro da caixa não dão NaN. Níveis do PR 37: a malha completa, o nível grosso (menos triângulos) e a tolerância zero (volta à completa).
- **Layout**: tamanhos e deslocamentos do `std430` conferidos, `validar()` (cobertura de todos os triângulos, caixas que envolvem o que há abaixo, índices). Precisão longe da origem do mundo. Vidro, triângulos degenerados e aparências inválidas ficam de fora.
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
