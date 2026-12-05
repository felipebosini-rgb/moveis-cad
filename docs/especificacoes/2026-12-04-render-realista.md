# Render Realista (PR 1 da fase A, "Realista rápido")

Origem: o plano de render próprio do Axiordos Arq. Este é o primeiro de quatro PRs. Ele entrega o modo de vista **Realista**, que desenha o projeto com luz física, sol com hora do dia, céu, sombras, oclusão de ambiente e curva de tom, tudo em wgpu 30, sem ray tracing e sem recursos opcionais do adaptador. Estado: implementado na branch `claude/project-thread-gaebxx`, para revisão.

## O que faz

`ModoVista::Realista` é um sexto modo do `Renderizador`, ao lado do Maquete. O código fica em `crates/vista3d/src/realista/`; `gpu.rs` só repassa a cena e chama `RenderRealista::desenhar` no lugar do passe de cor dos outros modos. O passe de identificadores (seleção) é o mesmo de antes, então a seleção e o contorno continuam funcionando.

- **Sol com hora e direção.** Posição pelas fórmulas da NOAA (data, hora local, fuso, latitude, longitude) com o ângulo do norte do projeto; ou direção manual (azimute e altura). Sol abaixo do horizonte = sem luz nem sombra do sol. A luz do sol vem em lux, com a atenuação de Rayleigh e de aerossol pela massa de ar (Kasten-Young).
- **Céu.** Procedural de Preetham ligado ao sol (padrão, turbidez 2,5); HDR equirretangular de arquivo `.hdr` (Radiance RGBE, leitor próprio); ou o HDR embutido (Poly Haven "Quarry 01", CC0, 1k, em `crates/vista3d/ativos/`, com a licença ao lado).
- **Luz de ambiente do céu (IBL).** Irradiância difusa em harmônicos esféricos de ordem 2 (SH9, convolução do cosseno); especular pré-filtrada por rugosidade num cubemap (GGX, importância); tabela BRDF de soma dividida de Karis (64x64). Tudo é calculado na CPU e só é refeito quando o céu ou o sol mudam.
- **Sombras do sol em cascata.** De 3 a 4 cascatas em um array de texturas `Depth32Float`, PCF com sampler de comparação, esfera envolvente e snap ao texel (estáveis ao mover a câmera), viés no receptor.
- **Oclusão de ambiente.** GTAO a partir da profundidade, com ruído fixo por pixel e desfoque bilateral (respeita profundidade) em dois passes.
- **Materiais metal-rugosidade.** Tabela de aparências na `CenaVista` (cor base, metálico, rugosidade, emissão) lida na GPU por `textureLoad` de uma textura `Rgba32Float`. Há espaço reservado (ver "PR 2") para textura, veio, transparência e reflexo.
- **Exposição e tom.** Exposição manual em EV (determinística; sem auto-exposição) e AgX. Saída no `FORMATO_COR` que o Slint mostra.
- **Antisserrilhado.** FXAA na navegação; acúmulo de quadros com deslocamentos subpixel fixos (Halton 2,3) na imagem final.
- **Duas qualidades**, em `QualidadeRealista::navegacao()` e `::imagem_final()`.
- **No app**: botão "Realista" na barra e no menu, e controles de hora do sol (passo de 30 min) e de direção do norte (passo de 15 graus).

## Como usar

```rust
let opcoes = OpcoesRealista::default().para_imagem_final();
renderizador.definir_cena(cena, centro);
renderizador.desenhar(&camera, &OpcoesDesenho { modo: ModoVista::Realista, realista: Some(&opcoes), ..Default::default() }, largura, altura);
```

- `vista3d::exemplos::cozinha_de_teste()` monta a cozinha de referência (a de `teste-render-ia/cena.html`: medidas, câmera e cores médias; 66 objetos, 16 aparências, 1488 triângulos). `camera_da_cozinha()` e `opcoes_da_cozinha(hora, qualidade)` completam o conjunto.
- `vista3d::memoria_estimada(largura, altura, &opcoes, triangulos, aparencias)` devolve a memória de GPU do Realista por categoria. O teste de GPU confere que a estimativa é **igual** à memória que o `RenderRealista` aloca de fato (`Renderizador::memoria_realista`).
- Bancada: `cargo run --release -p vista3d --example bancada_realista -- --quadros 10 --qualidade ambas --salvar PASTA`. Opções: `--qualidade navegacao|final|ambas`, `--hora H`, `--ev EV`, `--ceu procedural|hdr|arquivo.hdr`, `--largura`, `--altura`, `--adaptador baixo|alto|software`. Mede o primeiro quadro (compila shaders e calcula o céu na CPU), um quadro com o céu refeito (hora +0,5 h), e média, mínimo e máximo de N quadros parados, **com espera real da GPU** (`device.poll(wait)` dentro do tempo medido). Imprime a memória estimada e a alocada.

## Padrões (opções)

| Opção | Navegação | Imagem final |
|---|---|---|
| Mapa de sombra por cascata | 1024 | 2048 |
| Cascatas | 3 | 4 |
| PCF | 3x3 (raio 1) | 5x5 (raio 2) |
| Antisserrilhado | FXAA, 1 amostra | 4 quadros subpixel, sem FXAA |
| GTAO | 2 fatias x 4 passos | 4 fatias x 8 passos |
| Cubo do céu (lado) | 32 | 64 |

Comuns: sol ligado, data 20/03/2026 15h, fuso -3, São Paulo (ponto de partida, o produto é generalista; troque ou use a direção manual); norte 0 graus; `intensidade_ceu` 1,0; `exposicao_ev` 13,0 (céu aberto de dia, procedural); GTAO ligado, raio 600 mm, intensidade 1,0; alcance da sombra 40 m. `validada(limite)` traz tamanhos fora da faixa para ela (o limite de textura 2D é o do dispositivo; no Slint é 2048).

Mudar a **hora ou o céu** refaz o IBL (CPU); mudar câmera, exposição ou a cena **não** refaz.

## Escolhas técnicas e por quê

- **Só render passes (sem compute, sem buffers de armazenamento).** O Slint cria o dispositivo com os limites `downlevel_webgl2` (textura máxima de 2048, uniforme de 16 KB, sem compute). Para rodar no alvo (Intel UHD 620/Iris Xe em DX12 e Vulkan) e no lavapipe dos testes, tudo é passe de fragmento. O GTAO e o desfoque são passes de tela cheia.
- **Tabela de materiais em textura `Rgba32Float`, lida com `textureLoad`** (formato não filtrável, o que não importa sem filtro). Largura 1024 texels, 256 materiais por linha, até 2048 linhas. A aparência vai por vértice (índice), no formato de vértice que o `montagem.rs` já produz.
- **IBL na CPU.** Mantém o resultado idêntico no lavapipe e simplifica a limitação de compute. É barato para as resoluções usadas (no lavapipe, refazer o céu custa cerca de 40 ms na navegação, cubo de 32, e algo como 200 ms na imagem final, cubo de 64; o primeiro quadro inclui a compilação dos shaders).
- **Estabilidade das cascatas.** Esfera envolvente do tronco da cascata, com o raio **quantizado** e o início fixo, e origem alinhada ao texel. Sem isso o raio varia com a câmera e a sombra "pisca". Testado em `cascatas.rs`.
- **Acne e peter-panning em chapas de 15 a 18 mm.** Nada de viés de profundidade no passe de sombra. O viés é no receptor, em múltiplos do texel: deslocamento pela normal (cresce com o ângulo entre a normal e o sol) e um pequeno deslocamento em direção ao sol. Com 4 cascatas e 2048 texels o texel da primeira cascata fica em poucos milímetros, bem abaixo de 15 mm. O teste de GPU confere "sem acne" (plano iluminado sem manchas de sombra) e "sem peter-panning" (a sombra encosta no pé do objeto).
- **GTAO** (Jimenez et al., 2016, de fórmula publicada) em vez de SSAO de hemisfério: usa o horizonte por fatia e dá resultado mais estável com poucas amostras. O ruído é por pixel, **fixo** (função do pixel, sem relógio). O desfoque é bilateral por profundidade.
- **AgX** (constantes de Wrensch/Sobotka) em vez de ACES: não "queima" cores saturadas para o amarelo, o que importa para madeira e cor de móvel. A exposição é `1 / (1,2 x 2^EV)` sobre a luminância em nits (referência 1,2 = branco difuso a EV 0).
- **Preetham** (1999) em xyY, convertido para RGB linear em nits, mais um disco solar. Equivalente suficiente para o céu limpo, com poucas linhas.
- **Acúmulo de quadros em vez de supersample 2x.** O limite de textura de 2048 do Slint impede um alvo 2x de 1920x1080 (3840 de lado). A imagem final soma 4 quadros com deslocamento subpixel fixo (Halton 2,3), o que dá o mesmo ganho de borda de um 4x, sem alvo maior. A memória dos alvos fica em 47,5 MiB a 1080p.
- **Leitor Radiance RGBE próprio**, tratando o arquivo como dado não confiável: RLE novo, RLE antigo e sem compressão, orientação -Y/+Y; limites de 16384 por lado e 16 milhões de pixels; todo caminho de erro é um `ErroHdr`, sem pânico (testado com arquivos truncados e cabeçalhos mentirosos). O `Ceu::Hdr` guarda a imagem em `Arc` e é reduzida (`reduzida_para`) para a resolução do cubo.
- **Determinismo.** Sem relógio e sem aleatório sem semente: o ruído do GTAO, os deslocamentos subpixel (Halton) e a sequência do pré-filtro (Hammersley) são fixos. Os testes de GPU comparam **bytes** de duas renderizações e de dois `Renderizador` separados, em navegação e em imagem final.
- **`f32 -> f16` próprio** para subir o IBL, com arredondamento ao par (sem dependência nova).
- **Cor de saída.** O HDR (Rgba16Float) vai por tom e codificação sRGB no passe final, para o `FORMATO_COR` do Slint. Os outros modos não mudaram (o teste "Maquete inalterado" confere).

## Orçamento de memória e de tempo

Números a 1920x1080 (função `memoria_estimada`, igual ao alocado):

| Qualidade | Alvos | Sombras | Céu | Materiais+BRDF | Geometria (cozinha) | Total |
|---|---|---|---|---|---|---|
| Navegação | 47,5 MiB | 12,0 MiB | 1,1 MiB | 0,03 MiB | 0,15 MiB | 60,7 MiB |
| Imagem final | 47,5 MiB | 64,0 MiB | 1,2 MiB | 0,03 MiB | 0,15 MiB | 112,9 MiB |

A meta é abaixo de 1 GB de VRAM: o Realista usa cerca de 11% disso na imagem final. Cada vértice custa 36 bytes na geometria do Realista; uma cena de 1 milhão de triângulos fica em torno de 100 MiB a mais (o PR 4 trata de malhas pesadas).

Tempo por quadro, **lavapipe (CPU, só referência, não representa uma GPU)**, 1920x1080, 4 núcleos, 10 quadros parados, na cozinha de teste (arquivo `/mnt/project-files/render-realista/bench-lavapipe-1080p.txt`):

| Qualidade | Primeiro quadro | Com o céu refeito | Média | Mínimo | Máximo |
|---|---|---|---|---|---|
| Navegação | 394 ms | 282 ms | 242 ms | 235 ms | 248 ms |
| Imagem final | 770 ms | 824 ms | 621 ms | 604 ms | 654 ms |

A imagem final é uma soma de 4 quadros subpixel e já está inclusa nos 621 ms. Mesmo em CPU a meta de 2 s por imagem final fica cumprida com folga; **o número do Intel UHD/Iris Xe não foi medido** (não há essa GPU aqui). O Felipe roda a bancada no notebook dele; o custo dominante é preenchimento de pixel (GTAO e o passe principal), que numa iGPU costuma ser muito mais rápido do que o lavapipe, mas isso é estimativa, não medida.

## Igualdade de bytes entre GPUs

Garantida **no lavapipe** (mesma cena e opções, mesmos bytes, entre duas renderizações e entre dois `Renderizador`). **Entre GPUs diferentes não se exige igualdade de bytes**: o arredondamento de ponto flutuante, a filtragem e a precisão de `f16` mudam de um driver para outro. Os testes que comparam números usam tolerâncias.

## Limitações conhecidas

- **Sem iluminação global.** Só o sol direto e a luz do céu (IBL); a luz que quica nas paredes não existe. A luz de ambiente do céu não sabe se o ponto está dentro de um cômodo: o GTAO escurece cantos, mas um ambiente fechado vê "o céu inteiro" pelo IBL. É o ponto principal para melhorar o realismo de interiores (ver "PR 2" e "além do PR 4").
- **Janelas e sol.** O sol entra onde a geometria deixa (as sombras são reais), mas a luz do céu não é recortada pela janela.
- **HDR embutido: o sol dele é recortado.** O disco solar do `.hdr` passa de 30 mil nits e é limitado (`BRILHO_MAXIMO_AMBIENTE`) antes do IBL; o sol "de verdade" vem da luz direcional do `OpcoesSol`, que o usuário tem de alinhar com o sol do HDR à mão (no embutido: azimute 36 graus, altura 10 graus). Não há ainda um auxiliar que ache a direção do sol no HDR.
- **O Preetham é mais escuro e menos azul que um céu real** perto do horizonte; vale como luz, não como foto.
- **Peter-panning residual.** O viés no receptor (alguns texels da primeira cascata) é invisível a 1080p em chapas de 15 mm, mas pode aparecer em vistas muito próximas das cascatas distantes.
- **Sem textura, veio, transparência e reflexo** (PR 2). **Sem várias luzes** (PR 2).
- **Seleção/contorno no Realista**: usa o passe de ids antigo; não foi refeito para o look realista.
- **Imagem final automática no app**: ainda não. O app mostra a qualidade de navegação; a imagem final só sai pela API e pela bancada.
- **Limite de 2048**: não há saída acima de 2048 de lado. Para 4K (PR 3) é preciso pedir ao dispositivo limites maiores que o `downlevel_webgl2` do Slint, ou renderizar em blocos.

## O que fica para os PRs seguintes

- **PR 2**: texturas do catálogo com veio (os campos de textura, veio, transparência e reflexo já existem na tabela de aparências, sem uso; a `Rgba32Float` tem espaço), várias luzes e LED com potência e temperatura de cor, vidro e espelho (reflexo em espaço de tela e/ou sonda), luz do céu limitada pela abertura das janelas.
- **PR 3**: PNG até 4K (limites de dispositivo ou blocos) e passes para IA (cor, albedo, máscara, ids, profundidade, normais), imagem final automática no app.
- **PR 4**: simplificação de malhas pesadas e modo de compatibilidade (sem GTAO e com sombra mais simples, para GPUs fracas e navegador).

## Dúvidas que ficaram e o caminho escolhido

- **Cubemap do IBL calculado na CPU versus GPU.** Escolhida a CPU (determinismo e sem compute). Se o tempo de refazer o céu incomodar numa GPU fraca, o PR 2 pode mover o pré-filtro para passes de fragmento.
- **Hora padrão e lugar.** São Paulo, 20/03/2026 15h, só como ponto de partida; a cozinha de teste usa 15h30.
- **EV padrão 13.** Para o céu procedural de dia visto de fora ou por uma janela. Ao ar livre ao sol pleno, a regra do "sunny 16" dá EV 15; um interior com o sol entrando pela janela pede 12 a 13 (a cozinha de teste usa 12,5); o HDR embutido a EV 11,5 fica bom (capturas). Os textos de `opcoes.rs` e desta seção dizem o mesmo.
