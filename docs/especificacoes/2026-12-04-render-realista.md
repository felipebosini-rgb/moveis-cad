# Render Realista (PR 1, PR 2 e PR 3 da fase A, "Realista rápido")

Origem: o plano de render próprio do Axiordos Arq. O PR 1 entregou o modo de vista **Realista**, que desenha o projeto com luz física, sol com hora do dia, céu, sombras, oclusão de ambiente e curva de tom, tudo em wgpu 30, sem ray tracing e sem recursos opcionais do adaptador. O PR 2 (seção "PR 2", mais abaixo) acrescenta texturas com veio, luzes artificiais, vidro e espelho. O PR 3 (seção "PR 3") exporta a imagem final em PNG até 4K e os passes para a IA. Estado: implementado na branch `claude/project-thread-gaebxx`, para revisão.

## O que faz

`ModoVista::Realista` é um sexto modo do `Renderizador`, ao lado do Maquete. O código fica em `crates/vista3d/src/realista/`; `gpu.rs` só repassa a cena e chama `RenderRealista::desenhar` no lugar do passe de cor dos outros modos. O passe de identificadores (seleção) é o mesmo de antes, então a seleção e o contorno continuam funcionando.

- **Sol com hora e direção.** Posição pelas fórmulas da NOAA (data, hora local, fuso, latitude, longitude) com o ângulo do norte do projeto; ou direção manual (azimute e altura). Sol abaixo do horizonte = sem luz nem sombra do sol. A luz do sol vem em lux, com a atenuação de Rayleigh e de aerossol pela massa de ar (Kasten-Young).
- **Céu.** Procedural de Preetham ligado ao sol (padrão, turbidez 2,5); HDR equirretangular de arquivo `.hdr` (Radiance RGBE, leitor próprio); ou o HDR embutido (Poly Haven "Quarry 01", CC0, 1k, em `crates/vista3d/ativos/`, com a licença ao lado).
- **Luz de ambiente do céu (IBL).** Irradiância difusa em harmônicos esféricos de ordem 2 (SH9, convolução do cosseno); especular pré-filtrada por rugosidade num cubemap (GGX, importância); tabela BRDF de soma dividida de Karis (64x64). Tudo é calculado na CPU e só é refeito quando o céu, o sol, a rotação do HDR ou a resolução mudam. Num HDR de arquivo a fonte do IBL sai de uma cópia reduzida por média de blocos (cerca de 4 vezes o lado do cubo), o que evita o cintilar do especular ao girar o céu.
- **Sombras do sol em cascata.** De 3 a 4 cascatas em um array de texturas `Depth32Float` (sempre com 2 camadas ou mais, ver "Escolhas"), PCF com sampler de comparação, esfera envolvente e snap ao texel (estáveis ao mover a câmera e, na navegação, ao orbitar), viés no receptor.
- **Oclusão de ambiente.** GTAO a partir da profundidade, com ruído fixo por pixel e desfoque bilateral (respeita profundidade) em dois passes.
- **Materiais metal-rugosidade.** Tabela de aparências na `CenaVista` (cor base, metálico, rugosidade, emissão) lida na GPU por `textureLoad` de uma textura `Rgba32Float`. Textura, veio, transparência e reflexo entraram no PR 2 (seção abaixo).
- **Exposição e tom.** Exposição manual em EV (determinística; sem auto-exposição) e AgX. Saída no `FORMATO_COR` que o Slint mostra.
- **Antisserrilhado.** FXAA na navegação; acúmulo de quadros com deslocamentos subpixel fixos (Halton 2,3) na imagem final. O acúmulo soma a saída linear do AgX, e a codificação sRGB vem depois da soma.
- **Duas qualidades**, em `QualidadeRealista::navegacao()` e `::imagem_final()`.
- **No app**: botão "Realista" na barra e no menu, e controles de hora do sol (passo de 30 min) e de direção do norte (passo de 15 graus).

## Como usar

```rust
let opcoes = OpcoesRealista::default().para_imagem_final();
renderizador.definir_cena(cena, centro);
renderizador.desenhar(&camera, &OpcoesDesenho { modo: ModoVista::Realista, realista: Some(&opcoes), ..Default::default() }, largura, altura);
```

- `vista3d::exemplos::cozinha_de_teste()` monta a cozinha de referência (a de `teste-render-ia/cena.html`: medidas, câmera, cores médias e, desde o PR 2, as texturas; 67 objetos, 18 aparências, 5 texturas, 1500 triângulos). `camera_da_cozinha()` e `opcoes_da_cozinha(hora, qualidade)` completam o conjunto.
- `vista3d::memoria_estimada(largura, altura, &opcoes, triangulos, aparencias)` devolve a memória de GPU do Realista por categoria. A estimativa é **consistente com os descritores** que o `RenderRealista` cria (`Renderizador::memoria_realista` soma os mesmos tamanhos) e, no Vulkan, o teste de GPU compara cada grupo com o que o alocador do driver reservou de fato (`Device::generate_allocator_report`, por rótulo): o alocado nunca é menor que o estimado e passa dele em até 5 % nos alvos, sombras e céu (o preenchimento do driver). O buffer de vértices (32 bytes por vértice) é do `Renderizador` e não entra na conta do Realista.
- Bancada: `cargo run --release -p vista3d --example bancada_realista -- --quadros 10 --qualidade ambas --salvar PASTA`. Opções: `--qualidade navegacao|final|ambas`, `--hora H`, `--ev EV`, `--ceu procedural|hdr|arquivo.hdr`, `--largura`, `--altura`, `--adaptador padrao|baixo|alto|software`, `--limites app|webgl2`, `--relatorio ARQUIVO`, `--pausa|--sem-pausa`. Cada qualidade começa com um `Renderizador` novo e mede o primeiro quadro **frio** (compila shaders, gera as texturas na GPU e calcula o céu na CPU), um quadro com o céu refeito (hora +0,5 h), e média, mínimo e máximo de N quadros parados, **com espera real da GPU** (`device.poll(wait)` dentro do tempo medido). Imprime a memória estimada, a alocada e a do alocador do driver, o modo Maquete como referência e um resumo com as metas.
- **Bancada para o Windows, sem instalar Rust.** O fluxo `.github/workflows/bancada.yml` (disparo só manual, pela aba Actions, e só depois que o arquivo estiver na `main`: o GitHub só oferece "Run workflow" para fluxos da branch padrão; os minutos do Actions acabaram, por isso o `push` não dispara mais) compila a bancada em release para Windows x86_64 e publica o `.exe` (com um `LEIAME.txt`) como artefato do Actions. Aberta com dois cliques, ela roda sozinha com os padrões, mostra o adaptador e o backend, os tempos e a memória, grava `relatorio-bancada-realista.txt` ao lado do `.exe` e espera o Enter antes de fechar. Não abre janela: o dispositivo é criado sem superfície, pedido como o Slint 1.19 pede no app (backends do ambiente sem GL, preferência de energia do ambiente, funcionalidades não experimentais do adaptador, limites `downlevel_webgl2` **com as dimensões de textura do adaptador**, `MemoryHints::MemoryUsage`).

## Padrões (opções)

| Opção | Navegação | Imagem final |
|---|---|---|
| Mapa de sombra por cascata | 1024 | 2048 |
| Cascatas | 3 | 4 |
| PCF | 3x3 (raio 1) | 5x5 (raio 2) |
| Antisserrilhado | FXAA, 1 amostra | 4 quadros subpixel, sem FXAA |
| GTAO | 2 fatias x 4 passos | 4 fatias x 8 passos |
| Cubo do céu (lado) | 32 | 64 |
| Alcance das cascatas | estável na órbita (texel de ~1,8 a ~3,7 vezes maior; o maior valor é com a câmera perto de um móvel) | justo (texel menor, não pensado para girar) |

Comuns: sol ligado, data 20/03/2026 15h, fuso -3, São Paulo (ponto de partida, o produto é generalista; troque ou use a direção manual); norte 0 graus; `intensidade_ceu` 1,0; `exposicao_ev` 13,0 (céu aberto de dia, procedural); GTAO ligado, raio 600 mm, intensidade 1,0; alcance da sombra 40 m. `validada(limite)` traz tamanhos fora da faixa para ela (o limite de textura 2D é o do dispositivo; o mapa de sombra e a equirretangular do céu ficam em até 2048 de lado de qualquer modo, o piso do WebGL2 e dos testes).

Mudar a **hora ou o céu** refaz o IBL (CPU); mudar câmera, exposição ou a cena **não** refaz.

## Escolhas técnicas e por quê

- **Só render passes (sem compute, sem buffers de armazenamento).** O Slint 1.19 cria o dispositivo com os limites `downlevel_webgl2` (uniforme de 16 KB, sem compute), mas com as dimensões de textura do adaptador (`using_resolution`; em `i-slint-core`, `graphics/wgpu_30.rs`): a textura máxima no app é a da GPU (16384 no lavapipe), e só nos testes e no navegador (WebGL2) ela vale 2048. Os recursos do Realista são limitados a 2048 de lado para valer nos dois. Para rodar no alvo (Intel UHD 620/Iris Xe em DX12 e Vulkan) e no lavapipe dos testes, tudo é passe de fragmento. O GTAO e o desfoque são passes de tela cheia.
- **Tabela de materiais em textura `Rgba32Float`, lida com `textureLoad`** (formato não filtrável, o que não importa sem filtro). Largura 1024 texels, 256 materiais por linha, até 2048 linhas. A aparência vai por vértice (índice), no formato de vértice que o `montagem.rs` já produz.
- **IBL na CPU.** Mantém o resultado idêntico no lavapipe e simplifica a limitação de compute. É barato para as resoluções usadas (no lavapipe, refazer o céu custa cerca de 40 ms na navegação, cubo de 32, e algo como 200 ms na imagem final, cubo de 64; o primeiro quadro inclui a compilação dos shaders).
- **Estabilidade das cascatas.** Esfera envolvente do tronco da cascata, com o raio **quantizado** e o início fixo, e origem alinhada ao texel. Sem isso o raio varia com a câmera e a sombra "pisca". As divisões vêm do alcance da cena em profundidade de visão. Medir a projeção da caixa da cena na direção de visão (alcance "justo") fazia o raio das cascatas mudar em 18 de 359 passos de 1 grau numa órbita em torno do alvo da cozinha, e cada mudança faz as bordas das sombras saltarem. O alcance "estável" usa `(alvo − olho)·f + max(|horizontal| cosθ + vertical sinθ)`, que não depende do azimute: 0 mudanças na órbita. O preço é o pior azimute (na cozinha, com o alvo na parede do fundo, o texel da navegação vai de 1,6 / 3,6 / 8,1 mm para 2,9 / 6,6 / 16,2 mm), então ele vale na navegação (onde se orbita) e a imagem final, que não gira, usa o alcance justo (0,6 / 1,2 / 2,2 / 4,0 mm). Testado em `cascatas.rs`.
- **Sombra com 2 camadas no mínimo.** Com `cascatas = 1` a textura teria 1 camada, e no backend GL/WebGL o wgpu cria uma textura 2D simples que não casa com a vista `D2Array` do shader. A textura tem `max(cascatas, 2)` camadas, contadas na memória.
- **Acne e peter-panning em chapas de 15 a 18 mm.** Nada de viés de profundidade no passe de sombra. O viés é no receptor, em múltiplos do texel: deslocamento pela normal (cresce com o ângulo entre a normal e o sol) e um pequeno deslocamento em direção ao sol. Com 4 cascatas e 2048 texels o texel da primeira cascata fica em poucos milímetros, bem abaixo de 15 mm. Os testes de GPU conferem "sem acne" comparando o chão iluminado, a 10 e a 35 graus, com o mesmo quadro sem sombra (`alcance_sombra_mm = 1`; perda menor que 1 %, e com o viés zerado ela passa de 5 %: o teste reprova), e "sem peter-panning" medindo a sombra a 8, 10 e 14 mm do pé da chapa numa vista longe, na última cascata (com o viés multiplicado por 4 a luz vaza e o teste reprova).
- **GTAO** (Jimenez et al., 2016, de fórmula publicada) em vez de SSAO de hemisfério: usa o horizonte por fatia e dá resultado mais estável com poucas amostras. O ruído é por pixel, **fixo** (função do pixel, sem relógio). O desfoque é bilateral por profundidade.
- **AgX** (constantes de Wrensch/Sobotka) em vez de ACES: não "queima" cores saturadas para o amarelo, o que importa para madeira e cor de móvel. A exposição é `1 / (1,2 x 2^EV)` sobre a luminância em nits (referência 1,2 = branco difuso a EV 0).
- **Preetham** (1999) em xyY, convertido para RGB linear em nits, mais um disco solar. Equivalente suficiente para o céu limpo, com poucas linhas.
- **Acúmulo de quadros em vez de supersample 2x.** Um alvo 2x de 1920x1080 (3840 de lado) passa do piso de 2048 do WebGL2 e dos testes. A imagem final soma 4 quadros com deslocamento subpixel fixo (Halton 2,3), o que dá o mesmo ganho de borda de um 4x, sem alvo maior. A memória dos alvos fica em 47,5 MiB a 1080p. A soma é feita em **luz linear** (a média de valores já codificados em sRGB escurecia as bordas); o teste de GPU compara uma borda da imagem final com a média em luz de uma imagem do dobro da resolução.
- **Leitor Radiance RGBE próprio**, tratando o arquivo como dado não confiável: RLE novo, RLE antigo e sem compressão, orientação -Y/+Y; limites de 8192 por lado e 4096 x 2048 pixels (96 MiB no pior caso; um HDR de 8K precisa ser reduzido antes), a imagem decodificada direto num `Vec` só (sem pico duplo) e arquivo curto demais recusado antes de alocar; todo caminho de erro é um `ErroHdr`, sem pânico (testado com arquivos truncados e cabeçalhos mentirosos). Uma `ImagemHdr` montada à mão (campos públicos) passa por `validar()`: se não passa, o desenho usa o céu procedural padrão. O `Ceu::Hdr` guarda a imagem em `Arc` (a chave do céu segura o `Arc` e compara com `ptr_eq`, sem o problema ABA de guardar só o endereço) e é reduzida (`reduzida_para`) pelo **maior lado**, tanto para o fundo (até 2048) quanto para a fonte do IBL (cerca de 4 vezes o lado do cubo); reduzir só pela largura deixava um `.hdr` de 16 x 4096 virar uma textura de altura 4096, acima do limite.
- **Memória ao sair do modo.** Desenhar um quadro em outro modo solta os alvos e as sombras do Realista (de 50 a 110 MiB a 1080p; no primeiro quadro fora do modo, sem relógio: o `vista3d` roda no navegador e o app só redesenha quando algo muda). Ficam os pipelines, a tabela BRDF, o céu e os materiais (poucos MiB). `Renderizador::liberar_realista()` solta tudo. Voltar ao Realista recria os alvos no primeiro quadro.
- **Determinismo.** Sem relógio e sem aleatório sem semente: o ruído do GTAO, os deslocamentos subpixel (Halton) e a sequência do pré-filtro (Hammersley) são fixos. Os testes de GPU comparam **bytes** de duas renderizações e de dois `Renderizador` separados, em navegação e em imagem final.
- **`f32 -> f16` próprio** para subir o IBL, com arredondamento ao par (sem dependência nova).
- **Cor de saída.** O HDR (Rgba16Float) vai por tom e codificação sRGB no passe final, para o `FORMATO_COR` do Slint. Os outros modos não mudaram (o teste "Maquete inalterado" confere).

## Orçamento de memória e de tempo

Números a 1920x1080 (função `memoria_estimada`; no lavapipe/Vulkan o alocador do driver confere cada grupo, ver "Como usar"):

| Qualidade | Alvos | Sombras | Céu | Materiais+BRDF | Aparência por vértice (cozinha) | Total |
|---|---|---|---|---|---|---|
| Navegação | 47,5 MiB | 12,0 MiB | 1,1 MiB | 0,05 MiB | 0,02 MiB | 60,6 MiB |
| Imagem final | 47,5 MiB | 64,0 MiB | 1,2 MiB | 0,05 MiB | 0,02 MiB | 112,8 MiB |

A meta é abaixo de 1 GB de VRAM: o Realista usa cerca de 11% disso na imagem final. O Realista cria 4 bytes por vértice (o índice de aparência); os 32 bytes de posição, normal e cor são do buffer do `Renderizador`, que existe em todos os modos: uma cena de 1 milhão de triângulos fica em torno de 100 MiB a mais no total (o PR 4 trata de malhas pesadas). Na cozinha de teste o alocador do Vulkan soma 137 MiB com tudo (inclusive os alvos de id e o buffer de vértices do `Renderizador`). Fora do Realista, os alvos e as sombras são soltos (sobram 1,3 MiB).

Tempo por quadro, **lavapipe (CPU, só referência, não representa uma GPU)**, 1920x1080, 4 núcleos, 10 quadros parados, na cozinha de teste (arquivo `/mnt/project-files/render-realista/bench-lavapipe-1080p.txt`), com os limites do Slint:

| Qualidade | Primeiro quadro | Com o céu refeito | Média | Mínimo | Máximo |
|---|---|---|---|---|---|
| Navegação | 413 ms | 290 ms | 239 ms | 236 ms | 244 ms |
| Imagem final | 719 ms | 789 ms | 611 ms | 596 ms | 625 ms |

Para comparar, o modo Maquete na mesma cena e tamanho leva cerca de 41 ms. A imagem final é uma soma de 4 quadros subpixel e já está inclusa nos 611 ms. Mesmo em CPU a meta de 2 s por imagem final fica cumprida com folga; **o número do Intel UHD/Iris Xe ainda não foi medido** (não há essa GPU aqui). O Felipe mede no notebook dele com o `.exe` do fluxo `bancada.yml` (ver "Como usar") e o relatório `relatorio-bancada-realista.txt` traz o adaptador, o backend, os tempos e a memória; o resultado entra aqui. O custo dominante é preenchimento de pixel (GTAO e o passe principal), que numa iGPU costuma ser muito mais rápido do que o lavapipe, mas isso é estimativa, não medida.

## PR 2: texturas, veio, luzes, vidro e espelho

Tudo nesta seção vale só para o Realista; os outros modos não mudaram (os testes de Maquete e de seleção seguem iguais). O código novo está em `crates/vista3d/src/realista/{texturas,luzes,luzes_gpu,espelhos}`, no `shader.wgsl` e no `render.rs`.

### O que entrou

- **Aparência do material.** `modelo::Material.aparencia` (opcional, serializada só quando existe, então os arquivos antigos abrem e regravam sem diferença e não houve mudança de versão do formato) guarda um `PadraoMaterial` gerado por código (madeira, pedra, azulejo, piso, concreto, metal escovado, laminado) e tamanho, rugosidade, metálico, transparência e reflexo. Sem ela, vale uma regra pelo nome do material (`padrao_pelo_nome`: carvalho, granito, azulejo, inox...). Ver `crates/modelo/src/catalogo.rs`.
- **Texturas geradas (sem arquivos baixados).** Ruído de valor **periódico** (a textura repete sem emenda) e mipmaps **em luz linear**. Cada padrão gera cor (sRGB), rugosidade (no canal alfa; 128 = a rugosidade do material) e mapa de normais. **São geradas na GPU**, só com passes de fragmento (`texturas/gerador.wgsl`, `texturas/gpu.rs`: cor e altura em MRT, normais por diferenças centrais com volta, mipmaps por média 2x2, todas as geradas num único comando (só as fotos vão uma por comando), sem compute nem buffers de armazenamento e sem cópia grande na RAM); o gerador em Rust (`texturas/geradas.rs`) ficou como referência dos testes (a GPU confere com ele, no máximo 1 nível de diferença). Determinísticas: mesma semente, mesmos bytes **no mesmo dispositivo e driver** (entre GPUs não se exige igualdade de bytes). O conjunto de arrays que sai de uso (trocar de qualidade ou de cena) fica guardado na GPU (`MemoriaRealista::texturas_guardadas`) e volta sem gerar nada, com três limites: ficam os de **mesmo conteúdo** em outra qualidade (alternar navegação e imagem final) e, dos de outro conteúdo (material editado), **só o mais recente** (o "desfazer"); o total cabe no **maior orçamento que o próprio renderizador já usou** (uma máquina que trabalha com 64 MiB não guarda 384); e desenhar em outro modo (Sombreado, Maquete...) **solta o guardado** (o conjunto em uso fica). As fotos decodificadas (16 MiB de RAM cada a 2048) saem da memória assim que sobem para a GPU; um conjunto novo as decodifica de novo (0,1 a 0,7 s por foto). Sem textura com relevo (só fotos) o array de normais é de 1 x 1. A fibra da madeira e o hash do laminado dependem do lado (limitado por `lado/3`): a navegação não é uma prévia fiel dos mesmos pixels da imagem final. O lado (64 a 2048) vem da qualidade (1024 na navegação, 2048 na imagem final) e **cai sozinho** até a memória de texturas caber no orçamento (`orcamento_texturas_mib`: 128 MiB na navegação, 384 na imagem final); o mesmo lado quadrado vale para todas as camadas.
- **Foto do catálogo.** `Material.textura` decodificada com a crate `image` (PNG e JPEG; limites de 8192 por lado e 384 MiB de pixels decodificados), reduzida para no máximo 2048 (a decodificação lê as dimensões pelo cabeçalho e reduz em fluxo, linha a linha, sem pico de RAM) e ganha os mipmaps na GPU; a orientação EXIF é ignorada; o tamanho físico padrão é **a chapa inteira**. Imagem ilegível, grande demais ou vazia **cai na cor do material e avisa** (`Renderizador::avisos_realista`), sem pânico.
- **Veio da chapa.** `MalhaMundo` ganhou UV em mm no sistema local da peça (`u` ao longo do veio). `Chapa::veio` escolhe o eixo local do veio (`Indiferente` vale X); as bordas (fita) levam o veio contínuo da face vizinha. O shader divide o UV pelo tamanho físico da textura e usa `textureSampleGrad` (derivadas calculadas em fluxo uniforme). A normal vem do mapa com referencial tangente calculado das derivadas do UV (sem tangentes por vértice); a geométrica segue valendo para o viés da sombra.
- **Luzes artificiais** (`OpcoesRealista.luzes`, `Luz`): pontual, spot (abertura total, suavidade) e fita de LED (segmento com direção de emissão), em **lúmens** (lm/m na fita; ou watts com a eficácia em lm/W, 100 por padrão para LED) e **temperatura de cor em kelvin** (Krystek 1985, com a curva de Planck). Fotometria real: lúmens para candelas (pontual `lm / 4pi`; spot `lm / (2pi (1 - cos(meio-angulo)))`, com a **abertura = o ângulo em que a intensidade cai a 50 %** (convenção de catálogo e IES; o perfil é um smoothstep curto no cosseno, centrado nesse ângulo, e o fluxo nominal se conserva, testado)), `E = I cos / d^2` em lux, **a mesma escala do sol**. O alcance é onde a luz cai a um **limiar de iluminância que acompanha a exposição** (`limiar_para_ev`; de noite alcança longe, de dia menos; limitado a 50 m), com uma janela suave nos últimos 20 %. A fita é a **integral analítica** da linha (Lambert, `J0 = fluxo por metro / pi`; sem as manchas regulares de um número fixo de amostras) mais o especular por ponto representativo (com a normal perpendicular à reta, `n.d = b`; um teste compara o brilho da parede de metal sob a fita com o de 60 luzes pontuais de mesmo pico: razão entre 0,5 e 1,2, pois os pontos são isotrópicos e a fita é Lambert). Até 1024 luzes por quadro (as mais intensas).
- **Luzes por região da tela, na CPU.** Cada luz entra na lista das regiões de 32 x 32 px que o volume da luz (esfera de alcance; nos spots, o cone) toca, e a lista de cada região é **ordenada e cortada pela contribuição local** (estimativa I/d² da luz à região; máximo de 64 por região; o que passa disso é contado e descartado), de modo que num apartamento com mais de 120 spots cada região guarda as luzes que de fato a iluminam. Cada espelho planar tem a **própria grade**. A tabela de luzes (`Rgba32Float`, 4 texels por luz), a grade de regiões (`R32Uint`: `deslocamento << 8 | quantidade`) e a lista de índices (`R16Uint`) são **texturas lidas com `textureLoad`** (sem buffers de armazenamento, sem compute: vale no `downlevel_webgl2`). O shader soma só as luzes da região do pixel. **Custo de CPU** (release, 1920x1080, um núcleo, grade de spots, EV 0): `agrupar` leva 10,5 / 21 / 85 ms com 120 / 256 / 1024 spots (eram 27 / 55 / 224 ms: o spot só amostra o trecho do raio da região que passa perto da esfera do cone, com 8 amostras, e o que não depende da região sai do laço); e o último agrupamento da câmera e de cada espelho **fica guardado** enquanto luzes, limiar, matriz, tamanho e fundo da cena não mudam (`CacheDeAgrupamentos`: quadro parado e troca de qualidade custam zero). Reproduzir: `cargo test --release -p vista3d --lib medida_do_agrupamento -- --ignored --nocapture`. Com a região cheia (mais de 64 luzes), a ordem pela estimativa por região deixa de fora, no pior cenário medido (1024 spots a cada 0,5 m), ~1,4 % das 4 luzes mais perto do chão visto (a ordem pela intensidade global deixaria 30 %: há teste).
- **Sombra dos spots.** Os spots mais intensos com `sombra` ligada (até `sombras_spot`: 2 na navegação, 4 na imagem final; no máximo 4) têm um mapa de profundidade cada (512 / 1024 texels), num array de 2 camadas no mínimo, com PCF 3x3 e viés no receptor em múltiplos do texel. Pontuais e fitas **não têm sombra** (a luz atravessa a geometria; documentado).
- **Vidro.** Triângulos de aparência com `transparencia` > 0,02 saem dos passes de profundidade, sombra e sombreamento (listas de índices próprias, criadas só se há vidro) e são desenhados **depois do opaco** em duas subpassadas: o filtro multiplica o fundo por `(1 - Fresnel) x transparência x cor`, e a soma acrescenta o reflexo (Fresnel x IBL, mais o brilho do sol e das luzes). **Sem refração.** Multiplicar e somar não dependem da ordem entre vidraças.
- **Espelho plano.** Triângulos coplanares de aparência com `reflexo` > 0,5 formam os planos de espelho (achados uma vez por cena). Por quadro, os maiores visíveis (`espelhos_planares`: 1 na navegação, 2 na imagem final) ganham uma passada própria: a cena desenhada com a **câmera refletida** pelo plano, com o plano próximo trocado pelo plano do espelho (**corte oblíquo de Lengyel**, adaptado à profundidade 0 a 1, 1 mm à frente do espelho), sem GTAO, com o mesmo deslocamento subpixel do quadro. O reflexo fica numa camada de um array HDR; o pixel do espelho lê o texel da própria posição. Os demais espelhos (e os fora do quadro) refletem só o ambiente (IBL, como um metal liso). Só vale em perspectiva.
- **Cozinha de teste** (`vista3d::exemplos`): as texturas de `cena.html` geradas por código (carvalho com veio vertical nos aéreos e no painel, granito, azulejo 210 x 104 mm, piso 596 x 596 mm, inox escovado), cada peça com um trecho próprio da textura; **fita de LED** sob os aéreos (800 lm/m, 3000 K, de x = 980 a 3920 mm, a 330 mm do fundo, y = 1445 mm) e **2 spots** no teto (900 lm, 3000 K, 60 graus de abertura a 50 %, suavidade 0,35, x = 1700 e 3200 mm, a 650 mm da parede do fundo, apontados para baixo) com posições **estimadas**; **vidro do forno**; `opcoes_da_cozinha_noite` (21 h, sem sol, só as luzes). `sala_do_espelho()`: sala de 2,4 x 2,6 m com espelho, vidraça na janela, porta azul, bancada de carvalho com granito e um spot, para o espelho ter o que mostrar.

### Decisões técnicas

- **Luzes em `OpcoesRealista`, não em `CenaVista`.** A cena é refeita a cada edição do projeto; as luzes não devem refazer geometria nem texturas, e a gravação delas no arquivo do projeto fica para depois. Uma luz muda sem custo de cena.
- **Variáveis em textura, não em buffer.** O `downlevel_webgl2` não garante buffers de armazenamento nem compute; tabela, grade e lista de luzes são texturas (por isso o agrupamento é na CPU). No máximo 13 texturas de amostragem no passe principal (o piso do WebGL2 é 16).
- **Tabela de aparências inalterada.** Os campos de textura, transparência e reflexo já tinham lugar no PR 1.
- **Vidro sem ordenação por objeto** (o brief pedia "ordenado de trás para frente"): filtro multiplicativo e reflexo aditivo **comutam**, então a ordem não muda o resultado e o vidro não precisa de ordenação, nem de mistura de duas fontes (`dual-source`, que o WebGL2 não tem). O preço: o reflexo de uma vidraça não é atenuado pela que está na frente dela.
- **Espelho por câmera refletida** (e não reflexo em espaço de tela): é exato para um plano, não falha nas bordas da tela e custa um desenho extra da cena por espelho; só com espelho visível.
- **UV em mm no sistema local da peça**, com o tamanho físico da textura no shader: a mesma textura serve a peças de qualquer tamanho e o veio acompanha `Chapa::veio`.
- **Tudo é determinístico**: texturas por semente fixa, sem relógio. Os testes de GPU comparam bytes de duas renderizações (texturas, luzes, espelho).

### Orçamento

A 1920x1080 (lavapipe, CPU, só referência; arquivo `/mnt/project-files/render-realista/pr2-bench-lavapipe-1080p.txt`; 10 quadros parados, 4 núcleos; a memória é a alocada, igual à estimada):

| Cena | Qualidade | Média | Memória | Texturas | Luzes | Espelho |
|---|---|---|---|---|---|---|
| Cozinha de dia (sem luzes) | Navegação | 377 ms | 114,0 MiB | 53,3 MiB | 0,02 MiB | 0 |
| Cozinha de dia (sem luzes) | Imagem final | 1096 ms | 326,2 MiB | 213,3 MiB | 0,02 MiB | 0 |
| Cozinha à noite (fita + 2 spots) | Navegação | 394 ms | 116,3 MiB | 53,3 MiB | 2,3 MiB | 0 |
| Cozinha à noite (fita + 2 spots) | Imagem final | 1041 ms | 334,5 MiB | 213,3 MiB | 8,3 MiB | 0 |
| Sala do espelho | Navegação | 411 ms | 134,7 MiB | 32,0 MiB | 2,1 MiB | 9,9 MiB |
| Sala do espelho | Imagem final | 1502 ms | 289,1 MiB | 128,0 MiB | 8,3 MiB | 39,6 MiB |

Referência do PR 1 (cozinha sem texturas): 239 ms na navegação e 611 ms na imagem final; o PR 2 a leva a 351 e 1043 ms (as texturas e o mapa de normais custam amostragens por pixel, e o vidro do forno um passe a mais). A meta de memória (< 1 GB) está atendida nas três cenas. A de tempo (imagem final < 2 s) vale agora para o **primeiro quadro frio e a média**, e **em CPU só a média a atende**: o primeiro quadro frio da imagem final no lavapipe é de 2,5 s na cozinha de dia (era de 5,7 a 5,9 s com as texturas na CPU; a navegação, de 1,7 para 1,1 s), 2,3 s à noite e 2,4 s na sala do espelho, dos quais cerca de 1,3 s são a geração das texturas de 2048 emulada na CPU e cerca de 1,1 s o próprio quadro. A bancada só declara a meta de tempo atendida se os dois ficam abaixo; numa GPU de verdade o passe de geração é de ordem de grandeza menor, mas isso é estimativa, não medida. o número do Intel UHD / Iris Xe continua sem medida (a bancada do Windows precisa ser regenerada e rodada pelo Felipe). Maior consumo: as texturas de 2048 (213 MiB na imagem final da cozinha, dentro dos 384 MiB do orçamento; 5 texturas de cor e 5 de normais com mipmaps). Na máquina fraca, `lado_textura` e `orcamento_texturas_mib` reduzem isso sozinhos.

### O que não entrou e limitações (pendências)

- **Textura de decoração importada** (item 5 do brief). O importador de decoração não lê os bytes das imagens do arquivo, então não há o que decodificar; fica para quando o importador trouxer as imagens.
- **Ligação do editor e do app às fotos do catálogo.** `montar_com_imagens` recebe os bytes por recurso, mas o editor ainda não os mantém (hoje só chama `montar`, sem imagens): `Material.textura` funciona na API e nos testes, mas não chega ao app. Também faltam a interface das luzes (ponto, spot, fita) e a gravação delas no projeto.
- **Vazamentos de luz.** O sol e o IBL não conhecem o ambiente fechado (já era assim); pontuais e fitas não têm sombra, então atravessam paredes. Os spots só têm sombra até o limite da qualidade.
- **Vidro**: não projeta sombra, não aparece no reflexo do espelho, sem refração, a ordem entre vidraças é aproximada (ver acima).
- **Espelho**: só em perspectiva; no reflexo o sol usa as cascatas da câmera real (a sombra pode faltar em pontos que a câmera refletida vê e a real não); espelho sobre espelho reflete só o IBL; o fundo de uma chapa-espelho (plano paralelo a menos de 60 mm) não conta como outro espelho.
- **Custo do espelho**: um par de passadas (profundidade e sombreamento da cena) a mais por espelho visível e **por amostra do acúmulo**: na imagem final, 2 espelhos e 4 amostras são 16 passadas extras.
- **Luzes**: até 1024 por quadro e 64 por região de 32 px (as menos intensas somem em regiões muito cheias; `Agrupamento::regioes_cheias` conta quantas).
- **Navegação como o mip 1 da imagem final (não feito, de propósito).** A ideia: parâmetros físicos (por mm) em vez de por texel, e a navegação copiaria os níveis 1.. do conjunto de 2048 (`copy_texture_to_texture`), sem gerar nada. Não entrou por três motivos: (1) só ajuda quem já gerou o 2048; uma navegação a frio teria de gerar o de 2048 primeiro (justo o custo que a navegação evita) ou gerar o de 1024 direto, e aí o ganho some; (2) manter o de 2048 residente na navegação passa o uso de texturas de 53 para 213 MiB; (3) as frequências que hoje dependem do lado (`fibras_v = lado/3`, `poros_v = lado*2/5`, o hash por texel do laminado) existem para a textura não aliasar: com parâmetros só físicos, uma chapa de 2750 mm teria fibras mais finas que 3 texels a 1024 (ou a 2048) e a prévia aliasaria; e mudar essas contas muda os bytes de todos os padrões, a referência em Rust e as capturas. Se a navegação precisar ser uma prévia fiel da imagem final, o caminho é gerar a imagem final em 2048 uma vez e reduzir (custo de uma geração a mais), decisão para depois da bancada no Intel UHD/Iris Xe.
- **Sombra do spot ainda ~19 % curta no cenário original** (spot de 70 graus, suavidade 0,6, 1080p, imagem final: a razão com/sem sombra cruza 0,5 a 157 mm contra 194 mm geométricos, 81 %; o teste próprio, com suavidade 0,3, aceita de 85 a 115 %). O resto vem da discretização da borda no mapa (1 texel de 2 a 4 mm, ampliado pela razão vertical/horizontal) e do PCF; um mapa de 2048 só na imagem final resolveria, a 16 MiB a mais por spot com sombra.
- **Imagem de ids entre execuções.** A cor dos modos antigos sai igual byte a byte, mas a imagem de ids é uma permutação entre execuções (inclusive na `main`): `Id::novo` é UUID v4 e ordena os objetos. Não é regressão, mas impede comparar ids byte a byte entre execuções.
- **Tamanhos físicos mínimos.** O modelo aceita 0,01 mm; o gerador prende `espacamento_mm` em [1, 200] e `grao_mm` em [0,5, 100]. Um azulejo de "0,01 mm" vale e repete ~30 000 vezes numa chapa; talvez subir o mínimo das peças para 0,5 mm na validação do modelo.

## PR 3: exportação de imagem (PNG até 4K) e passes para a IA

Código em `crates/vista3d/src/exportacao/` (`blocos`, `png`, `passes`, `json`, `medidas`, `memoria`, `imagem`), `realista/janela.rs`, `realista/render/passes.rs` e, no app, `crates/app/src/imagem_ui.rs`. O `vista3d` continua sem relógio, sem sistema e sem gravar arquivos: ele devolve bytes (`ImagemExportada`, `PassesIa::arquivos`) e o app grava.

### API

```text
let pedido = PedidoExportacao::nova(largura, altura, &opcoes).com_passes();   // passes são opcionais
let img = renderizador.exportar_imagem(&camera, &pedido, Some(&mut |feito, total| continuar))?;
img.png_da_cor(&textos)?                         // o PNG da imagem final
img.passes.unwrap().arquivos("nome", &textos)?   // nome-albedo.png, -profundidade.png, ... -medidas.json
```

`progresso(feito, total)` é chamado antes de cada bloco, **de novo** depois de a cor do bloco ser lida (antes dos passes), a cada faixa de linhas dos passes e no fim com `total, total`; devolver `false` em **qualquer** desses pontos cancela (`ErroExportacao::Cancelada`, nada é devolvido), inclusive numa imagem de um bloco só (o caso do app). Um desenho já enviado à GPU não é interrompido: o cancelamento vale a partir do ponto seguinte. `ErroExportacao` também diz tamanho inválido, limite de textura baixo demais para a margem, falha de leitura da GPU e **`MemoriaInsuficiente`**: `exportar_imagem` roda dentro de escopos de erro do wgpu (falta de memória e validação; `Renderizador::capturar_erros_de_gpu`), então uma falha da placa de vídeo (a falta de memória ao criar os alvos de 4K numa integrada) volta como `Err`, e não como pânico no dispositivo do Slint, que não tem tratador de erros.

### Tamanhos

Predefinidos: 1280 x 720, 1920 x 1080, 2560 x 1440 e 3840 x 2160 (`TAMANHOS_PREDEFINIDOS`). Personalizado: cada lado de 16 a **3840 px** (`LIMITE_MAIOR_LADO`; o limite vale para os dois lados), na proporção da vista (`ProporcaoDaImagem::DaVista`) ou numa escolhida (`Fixa`); `tamanho_pelo_maior_lado` converte "maior lado + proporção" em largura e altura. A câmera é a da vista: o ângulo de visão vertical fica e a largura segue a proporção da imagem (uma vista fora de 16:9 enquadra mais ou menos nas laterais do que a exportação 16:9; use "proporção da vista" para o mesmo quadro).

### Imagem em blocos

O Realista só desenha em alvos de até o limite de textura do dispositivo (2048 nos testes e no WebGL2, o do adaptador no app: 16384 no lavapipe). Acima disso, a imagem é feita em **blocos com margem** (`planejar_blocos`):

- Cada bloco é desenhado por inteiro com uma matriz de **janela** (`JanelaImagem`: o canto do bloco e o tamanho da imagem inteira): o pixel do alvo é o pixel da imagem inteira (a matriz de projeção é multiplicada por uma escala e um deslocamento em NDC). O ruído do GTAO, o dither e o teto do raio do GTAO (`0,3 x altura_total`) usam coordenadas e altura da **imagem inteira**, não do bloco; a grade das luzes tem o mesmo alinhamento (margem múltipla de 32 px). Só o conteúdo (sem a margem) vai para a imagem.
- **Margem** (`margem_necessaria`): `ceil(0,3 x H) + 1` (alcance do GTAO e normal pelos vizinhos) + 8 (os dois desfoques do GTAO, 4 + 4) + 9 com FXAA (8 de alcance + 1), arredondada para cima a múltiplo de 32; 0 sem GTAO e sem FXAA. Nas bordas da imagem a margem é cortada (a leitura prende na borda como na imagem inteira). A 4K com limite 2048 são 24 blocos de até 1984 x 1760 e margem de 672 px (a margem grande vem do teto do raio do GTAO, que acompanha a altura da imagem).
- **Altura máxima com textura de 2048** (R6 da revisão): a margem acompanha a altura da imagem **inteira** e um bloco do meio tem margem dos dois lados, então acima de certa altura a margem não deixa área útil (`LimiteBaixoDemais`). Com textura de 2048 (o navegador, os testes) a altura máxima é **3276 px** na imagem final (GTAO sem FXAA) e **3246 px** com FXAA; 2160 x 3840 e 3840 x 3840 **não saem** com limite 2048 (a largura não importa: 3840 x 3276 sai). `maior_altura_exportavel(limite, qualidade, gtao)` calcula o limite antes de exportar. Com textura de 4096 ou mais (o app: 8192 ou mais) toda altura até 3840 serve. Limitar o raio do GTAO em pixels a um teto fixo removeria a restrição, mas mudaria os bytes da vista na tela: fica para o PR 4 (modo de compatibilidade).
- **Teste contra a imagem inteira** (`imagem_em_blocos_e_igual_a_imagem_inteira_*`, em navegação e em imagem final, 4 blocos): diferença média 0,0012 em 255, 3 a 5 pixels acima da tolerância e **0 nas emendas** (média 0,0012 a 0,0016). O controle sem margem (`margem_forcada = Some(0)`) dá 12,5 a 13,0 nas emendas e mais de 1500 pixels ruins: o teste reprova sem a margem. As sombras das cascatas são refeitas por bloco (ver pendências).

### PNG

Crate `image` (`png`, já no projeto), 8 bits sRGB para a imagem e os passes coloridos, cinza de 8 e de 16 bits para os outros; compressão rápida e filtro adaptativo. Texto: `Software = "Axiordos Arq (vista3d) <versão>"` e o que o chamador passar em `textos` (chunks `tEXt`, ou `iTXt` se tiver acento), mais o chunk `sRGB` nos coloridos. **Sem data e hora** (o `vista3d` não tem relógio). Os chunks são inseridos logo depois do `IHDR` (CRC-32 próprio, conferido em teste).

### Os passes

Todos no mesmo quadro, câmera e tamanho da imagem final, desenhados **depois** dela, num só desenho com 4 alvos `Rgba8Unorm` (`fs_passes`), sem antialiasing (nenhum valor é misturado: um id tem de ser exato) e com a mesma geometria, matriz e janela. O desenho dos passes e o da cor usam os mesmos vértices e a mesma matriz, e os testes conferem o alinhamento pixel a pixel (0 divergências em 120 000 pixels de uma cena de 3 caixas). Quando a imagem final tem antialiasing, a borda dela é mais suave que a dos passes: é o esperado.

| Arquivo | Formato | Significado |
|---|---|---|
| `nome-albedo.png` | RGB 8 bits sRGB | cor base do material no pixel, sem luz nem sombra (vazio = branco 255,255,255) |
| `nome-profundidade.png` | cinza **16 bits** | distância (mm) do ponto ao **plano da câmera**, ao longo da direção de visão; **1 mm por degrau**; 0 = vazio; satura em 65534 (65,5 m) |
| `nome-normais.png` | RGB 8 bits | normal **geométrica** no espaço da câmera: x para a direita da imagem, y para cima, z para a câmera; cor = `(n + 1) / 2 x 255` (vazio = 128,128,255); sem mapa de normais |
| `nome-ids.png` | RGB 8 bits | id do objeto = `R + 256 G + 65536 B` (os mesmos ids do passe de seleção; 0 = vazio) |
| `nome-grupos.png` | cinza 8 bits (16 bits com mais de 255 grupos) | índice do **grupo** x passo: passo 20 até 12 grupos e `255 / n` até 255 grupos; **com mais de 255 grupos o arquivo é cinza de 16 bits com o próprio índice** (passo 1, satura em 65 535), e o JSON diz o formato em `passes.grupos.formato`; 0 = vazio; os índices e nomes estão no JSON. **É o `ids.png` do protótipo** (ver abaixo) |
| `nome-mascara.png` | cinza 8 bits | **255 = travado**, **128 (0x80) = livre**, **0 = vazio** (as cores do protótipo) |
| `nome-contornos.png` | cinza 8 bits | 255 onde o objeto **ou o material** muda para um vizinho de 4 (linha de 2 px); o resto 0 |
| `nome-medidas.json` | JSON UTF-8 | o contrato abaixo |

**Correspondência com o protótipo (`teste-render-ia/`).** O nome "ids" é ambíguo: o `-ids.png` daqui é o id de **objeto** em RGB de 24 bits (para quem quer o objeto exato); o **`ids.png` que `conferir.py` e `analisar.py` esperam é o nosso `-grupos.png`** (cinza `índice x 20`, lido com `imread(..., 0)`). Chamadas: `python3 -I conferir.py nome-albedo.png nome-grupos.png ia.png [rótulo]` e `python3 -I analisar.py nome-albedo.png nome-mascara.png ia.png saida rótulo nome-grupos.png`. Passar o `-ids.png` aos scripts dá lixo (o `imread(..., 0)` converte RGB em luminância). Os scripts assumem a **ordem e os nomes dos 12 grupos do protótipo** (`GRUPOS`) e o passo 20: para a cozinha de teste use `PedidoExportacao::ordem_dos_grupos = GRUPOS_DO_PROTOTIPO`. **No app a ordem dos grupos é a da cena** (e o passo cai para `255 / n` acima de 12 grupos), então os scripts do protótipo só valem lá com a cena do protótipo; o serviço de IA deve ler os nomes e os índices do JSON, não supor a lista do protótipo. Com mais de 255 grupos o `imread(..., 0)` do OpenCV reduz o PNG de 16 bits para 8 e os grupos voltam a colidir: use o JSON (`grupos[].cinza`) e leia o PNG como 16 bits (`cv2.IMREAD_UNCHANGED`).

**Deslocamento de 0,1 px.** Os passes são desenhados no **centro do pixel**, sem deslocamento. A imagem final de várias amostras usa a sequência de Halton (2, 3) menos 0,5, que **não tem média zero** (com 4 amostras, (−0,094; −0,111) px): ela fica cerca de **0,1 px** para cima e para a esquerda em relação aos passes. É desprezível para a IA e não foi corrigido porque centralizar a sequência mudaria os bytes da imagem final.

**Regra de classificação travado/livre** (um único ponto de mudança: `RegrasDeClasse` em `exportacao/passes.rs`, e o `PapelIa` do objeto, que sobrepõe a regra): `ReferenciaObjeto::Chapa` (peça de móvel fabricado) é **travada** (a IA só muda a luz, a forma e a cor são nossas); decoração e eletrodoméstico/cuba/objeto importado são **livres** (a IA pode dar acabamento realista); o ambiente (paredes, piso) é **livre**; `RegrasDeClasse::forcadas` sobrepõe por id. Quem monta a cena pode dar `PapelIa { grupo, tipo }` ao objeto (a cozinha de exemplo e o `montar_com_imagens` fazem isso).

**Grupos (a chave nunca é o nome).** O grupo de um objeto é decidido pela **chave** (`ChaveDoGrupo`): o rótulo do `PapelIa` (objetos com o mesmo rótulo explícito formam um grupo: as peças de uma geladeira), ou, sem papel, o **móvel** (chapa) ou o **próprio objeto** (decoração). O nome é só o rótulo de exibição e é **único na cena**: dois móveis "Balcão" são "Balcão" e "Balcão (2)", duas decorações "Cadeira" são dois grupos ("Cadeira", "Cadeira (2)") e uma decoração chamada "Balcão" não entra no grupo do móvel "Balcão" (vira "Balcão (2)", livre, com a caixa do mundo dela). O `montar_com_imagens` dá a cada móvel **e a cada decoração** um rótulo único do mesmo conjunto. Só grupos com papel usam as medidas do móvel (`dimensoes_dos_grupos`).

### JSON de medidas (contrato com o serviço de IA)

`PassesIa::medidas` / `nome-medidas.json`. Chaves em ordem fixa, números sem zeros inúteis, **versão 1** (campo `versao`; mudar o significado de uma chave sobe a versão). Unidade mm; eixos do mundo: X e Y no piso e Z para cima.

```text
{ "formato": "axiordos-medidas", "versao": 1, "unidade": "mm", "eixos_do_mundo": "...",
  "imagem": { "largura": 1920, "altura": 1080 },
  "camera": { "projecao": "perspectiva" | "ortogonal", "posicao_mm": [x,y,z], "alvo_mm": [x,y,z], "cima": [x,y,z],
              // perspectiva: "campo_de_visao_vertical_graus": 52, "campo_de_visao_horizontal_graus": 81.856
              // ortogonal:   "altura_ortogonal_mm": 3200   (a altura da janela da vista, em mm; sem campos de visão)
              "plano_proximo_mm": 100, "plano_distante_mm": 50000 },
  "passes": { "albedo": {...}, "profundidade": {...}, ... },     // a tabela acima, legível por máquina
  "grupos": [ { "indice": 5, "nome": "Geladeira", "tipo": "movel" | "decoracao" | "ambiente",
                "classe": "travado" | "livre", "cinza": 100,
                "dimensoes_mm": { "largura": 750, "profundidade": 750, "altura": 1900,
                                  "origem": "movel" | "caixa_do_mundo" },
                "retangulo": { "x", "y", "largura", "altura" },     // em pixels da imagem
                "pixels_visiveis": 258785, "objetos": [ids] } ],
  "vao_maximo_mm": 1500,
  "vaos": [ { "tipo": "horizontal" | "vertical", "eixo": "x" | "y" | "z",
              "grupo_a": 5, "grupo_b": 6, "nome_a": "Geladeira", "nome_b": "Balcão",
              "vao_mm": 80, "inicio_mm": 870, "fim_mm": 950, "aproximado": false } ],
  "objetos": [ { "id", "nome", "tipo": "movel" | "chapa" | "decoracao" | "ambiente", "classe", "grupo", "grupo_indice",
                 "caixa_mm": { "minimo": [..], "maximo": [..], "largura", "profundidade", "altura" },   // do mundo
                 "peca_mm": { "comprimento", "largura", "espessura" },   // só nas chapas (medida real da peça)
                 "retangulo": { "x", "y", "largura", "altura" },
                 "pixels_visiveis", "pixels_sem_oclusao", "fracao_visivel": 0..1,
                 "parcialmente_fora_do_quadro": true | false } ] }
```

Na câmera, a palavra da projeção é a do código (`perspectiva` ou **`ortogonal`**, que é `Projecao::Ortogonal`; não existe "paralela") e a ortogonal traz **`altura_ortogonal_mm`** (a altura do volume de vista, em mm) no lugar dos dois campos de visão; os planos próximo e distante valem nas duas. `grupo_indice` e `grupos[].indice` são os mesmos índices dos `-grupos.png`; `cinza` é o `indice x passo` (até 255, ou o índice em 16 bits).

Só entram objetos **visíveis** (algum pixel nos ids). As chapas ficam agrupadas pelo móvel (`grupo`, `grupo_indice`); `dimensoes_mm` do grupo de móvel vem do **quadro do próprio móvel** (largura x altura x profundidade do móvel inteiro, `origem: "movel"`; não depende de o móvel estar girado no mundo: o teste `movel_girado_tem_no_json_as_medidas_do_movel` exporta dois móveis-caixa girados 0/0, 30/90 e -45/180 graus de ponta a ponta na GPU e confere largura 800 x profundidade 550 x altura 720 e 400 x 300 x 900, mais o retângulo exato de cada grupo e de cada objeto) e, para decoração e ambiente, da caixa no mundo (`caixa_do_mundo`). `fracao_visivel` = pixels visíveis / pixels que o objeto cobriria sem nada na frente (rasterização na CPU com corte de plano próximo e distante, amostra no centro do pixel), no máximo 1; `parcialmente_fora_do_quadro` avisa que a fração só vale para o que está no quadro. Teste (`o_json_da_cozinha_traz_as_medidas_da_cena_de_teste`): balcão 3000 x 870 x 606, aéreos 3000 x 700 x 395, geladeira 750 x 1900 x 750 e bancada 3020 x 40 x 620 batem com a cena de teste.

#### Vãos (`"vaos"`)

O Felipe pediu (2026-12-04) que a IA receba larguras, alturas, profundidades **e vãos**. Um vão é a folga em mm entre dois grupos vizinhos, calculada sobre a **caixa de cada grupo no mundo** (alinhada aos eixos; todas as peças dele, visíveis ou não) em `exportacao/vaos.rs`. A regra:

- Participam os grupos de **móvel e de decoração** (eletrodomésticos, cuba, painel...), **não** o ambiente (parede, piso, teto, azulejo, janela).
- Para cada eixo (X e Y: **horizontal**; Z: **vertical**) e cada par `A`, `B` com `A.max <= B.min` no eixo, o vão é `B.min - A.max` quando: **(1)** `0 <= vão <= 1500 mm` (**vão máximo considerado**, `vao_maximo_mm`; acima disso os dois não são vizinhos; 0 = encostados; caixas que se sobrepõem não têm vão); **(2)** nos outros dois eixos as caixas se sobrepõem (mais de 0,5 mm) e a área da sobreposição é pelo menos **metade da área do menor** neste plano: no horizontal o plano é (o outro eixo horizontal, Z), ou seja, **lado a lado ao longo da mesma parede e na mesma faixa de altura**; no vertical é o do piso (X, Y), ou seja, **o topo do de baixo sob a base do de cima** (bancada e aéreo); **(3)** **ninguém ocupa o vão**: nenhum outro grupo `C` ocupa parte do trecho entre os dois no eixo (`C.min < B.min` e `C.max > A.max`; `C` pode começar antes do vão ou terminar depois dele, como o móvel que contém um forno embutido) e cobre metade ou mais da sobreposição: o balcão não tem vão com o aéreo (a bancada ocupa o trecho entre eles), o forno embutido no balcão não tem vão com o painel da ponta (entre eles há balcão), e a bancada tem vão com o aéreo (o cooktop sobre ela cobre só uma parte).
- `grupo_a` é sempre o de **menor coordenada** no eixo (esquerda em X, à frente em Y, embaixo em Z); `inicio_mm` é a face de A e `fim_mm` a de B (em mm do mundo); a lista é ordenada por eixo (X, Y, Z), depois `grupo_a` e `grupo_b`. Só saem vãos em que os **dois grupos estão no JSON** (visíveis), mas um grupo escondido ainda bloqueia.
- **Limite de exatidão**: a caixa de um móvel girado fora dos múltiplos de 90 graus é a envolvente dele, maior que o móvel; o vão sai com **`aproximado: true`** (a deteção compara a caixa do mundo com as medidas do próprio móvel). Para decoração girada a caixa também é a envolvente, mas o programa não tem como saber (`aproximado` não a marca). O vão é sempre ao longo de um eixo do **mundo**, não do móvel.
- Teste da cozinha (`os_vaos_da_cozinha_batem_com_a_cena_de_teste`, medidas do `cena.html`): geladeira-balcão 80, geladeira-bancada 70, geladeira-aéreos 80, balcão-painel 12, bancada-painel 2, cooktop-cuba 190 e, na vertical, bancada-aéreos 540, cooktop-aéreos 530, cuba-aéreos 237 e balcão-bancada 0, bancada-cooktop 0, bancada-cuba 0 e cuba-painel 262; a lista é **exata** (14 vãos): nenhum vão do forno, nem balcão-aéreos.

### Comparação com o protótipo (`teste-render-ia/cozinha-*.png`)

Mesma câmera (o protótipo tem 2560 x 1440 = 1280 x 720 com `deviceScaleFactor` 2; comparamos pixel a pixel a 1280 x 720 amostrando o dobro). Teste `passes_da_cozinha_conferem_com_as_imagens_do_prototipo` (ignora com aviso se as imagens não existem): **máscara igual em 99,85 % dos pixels, grupo igual em 99,77 %, diferença média do albedo 5,9 / 255** (as diferenças são as da geometria: a janela é uma abertura aqui e um painel lá, cilindros de 32 lados). Os scripts `conferir.py` e `analisar.py` do protótipo precisam de `cv2`, que **não está** instalado neste ambiente (`python3 -I -c "import cv2"` falha) e nada foi instalado: **não foram executados**; a conferência estrutural acima é a que vale.

### Memória (4K em menos de 1 GB)

`exportacao::memoria_da_exportacao` (função pura) estima GPU (alvos do Realista no **maior bloco**, alvos do `Renderizador` 12 B/px, alvos dos passes 20 B/px, buffer de leitura) e processo (cor 3 B/px; passes 17 B/px; PNG no pior caso; a leitura dos passes é em **faixas de 256 linhas**, não os quatro alvos inteiros). **Imagem de um bloco só, com passes: os alvos de tela saem antes dos passes** (O4 da revisão). Os passes não leem o HDR, o acúmulo, a profundidade nem o GTAO do Realista, nem a cor, o id e a profundidade do `Renderizador`: depois de ler a cor, a exportação solta esses alvos (285 MiB a 4K) e só então cria os alvos dos passes (158 MiB); no fim solta os dos passes, e o app solta o `Renderizador` inteiro antes de codificar e gravar os PNG. O pico da GPU é o **maior das duas fases**, não a soma (`gpu_pico` na estimativa). Os pixels saem **idênticos** (conferido byte a byte nos 8 arquivos); o custo é recriar os alvos na exportação seguinte (+3 % com a cena pronta). Em blocos os alvos de tela são reaproveitados no bloco seguinte e a soma continua valendo.

Medido no lavapipe (release; `bancada_realista --exportar`, o relatório está em `pr3-bench-lavapipe-exportacao.txt`; a linha 4K com passes é a de **depois** da correção):

| Tamanho (limite de textura) | Passes | Blocos | GPU estimada / alocador do driver no fim | Pico do processo (VmHWM)* |
|---|---|---|---|---|
| 1920 x 1080 (16384) | não | 1 | 358 / 351 MiB | 527 MiB |
| 1920 x 1080 (16384) | sim (antes: 397 / 390 MiB, 599 MiB) | 1 | 358 / 280 MiB | 568 MiB |
| 3840 x 2160 (16384) | não | 1 | 595 / 564 MiB | 798 MiB |
| 3840 x 2160 (16384) | sim, **antes** da correção | 1 | 753 / 722 MiB | **1079 MiB** |
| 3840 x 2160 (16384) | sim, **depois** da correção | 1 | **595 / 280 MiB** | **777 MiB** |
| 3840 x 2160 (2048, como o WebGL2) | não | 24 | 400 / 334 MiB | 662 MiB |
| 3840 x 2160 (2048, como o WebGL2) | sim | 24 | 467 / 364 MiB | 826 MiB |

\* No lavapipe a "GPU" é a própria RAM do processo, então o pico inclui a placa de vídeo emulada e os 94 MiB do programa parado. Numa GPU de verdade a conta separa: 4K com passes numa imagem só usa **cerca de 0,58 GiB de memória de vídeo** e **cerca de 0,3 GiB de RAM** (soma estimada de 0,87 GiB, **abaixo de 1 GB**); sem os passes e em blocos também cabe. No app soma-se o `Renderizador` da tela (cerca de 140 MiB a 1080p no Realista de navegação): se ainda apertar numa integrada, `liberar_realista` durante a exportação é o próximo passo. O teste unitário `quatro_k_cabe_em_um_gigabyte_na_gpu_e_no_processo` exige agora a soma abaixo de 1 GiB em **todos** os casos, e `a_exportacao_solta_os_alvos_de_tela_e_dos_passes` (GPU) confere que nada fica alocado ao fim e que a exportação seguinte dá os mesmos bytes.

**Espera da GPU (R1)**: `device.poll(wait_indefinitely)` segura o `snatchable_lock` do dispositivo durante toda a espera, e o `present` da superfície do Slint o pede para escrita; a leitura espera agora com `poll(Poll)` + `try_recv` (cede a vez, depois dorme 1 ms), então a janela não congela. Sonda do revisor (4K em 24 blocos, lavapipe): pior `destroy` de textura em outra thread de 192 para 1,4 ms; tempo da exportação igual. Não medido numa GPU real (o TDR de 2 s do Windows numa UHD 620 pode pedir quebrar o desenho de 4K em envios menores).

### Tempo (lavapipe, CPU de 4 núcleos, release, cozinha, qualidade final)

| Tamanho | Passes | Exportação fria | Com a cena pronta | Com os PNG |
|---|---|---|---|---|
| 1920 x 1080 | não | 2,7 s | 1,1 s | 1,1 s |
| 1920 x 1080 | sim | 3,1 s | 1,3 s | 1,3 s |
| 3840 x 2160 | não | 6,6 s | 4,4 s | 4,5 s |
| 3840 x 2160 | sim (depois da correção de memória; antes 7,9 / 5,2 / 5,4 s) | 7,8 s | 5,6 s | 5,8 s |
| 3840 x 2160, em 24 blocos (limite 2048) | não / sim | 37 / 39 s | 34 / 36 s | |

Os passes custam cerca de 20 % a mais (um desenho a mais, leitura e PNG). **Em blocos o custo é de 7 a 8 vezes o da imagem inteira**: a margem de 672 px multiplica por 10 os pixels desenhados e as sombras das cascatas são refeitas em cada bloco. No app (limite de textura da GPU, 8192 ou mais) o 4K é desenhado **inteiro**; os blocos só valem para GPUs de limite pequeno e para o navegador. Não medido: Intel UHD 620 / Iris Xe.

### App

Na barra do Realista, **Exportar imagem** abre o diálogo (tamanho HD, Full HD, QHD ou 4K; "usar a proporção da vista"; "salvar também os passes para a IA"; um resumo com o tamanho, os blocos e a memória estimada) e depois o "Salvar como" do sistema (`rfd::AsyncFileDialog`, sem travar o laço de eventos). A exportação roda **numa thread própria** com um `Renderizador` novo sobre o mesmo `Device` e `Queue` do Slint e uma `Arc<CenaVista>` imutável; a faixa de andamento no rodapé da área de abas mostra o bloco em curso, tem o botão "Parar" e, no fim, o resultado (com o caminho). O Slint continua desenhando (a captura `pr3-app-exportando-faixa.png` foi tirada com o 4K em andamento). Arquivos: `nome.png` e, com os passes, `nome-albedo.png`, `-profundidade.png`, `-normais.png`, `-ids.png`, `-grupos.png`, `-mascara.png`, `-contornos.png` e `-medidas.json`.

**Gravação** (`gravar_conjunto`): **tudo ou nada**. Cada arquivo é gravado primeiro num temporário na mesma pasta (`nome.png.parcial`...) e só depois de todos gravados os temporários são renomeados; uma falha (disco cheio, permissão) apaga os temporários e **não altera nenhum arquivo existente** (sem PNG truncado nem conjunto misto de passes novos e velhos); um destino que é pasta é recusado antes de gravar. Os nomes dos passes juntam o sufixo (`SUFIXOS_DOS_PASSES`) ao caminho como `OsString`, **sem `to_string_lossy`**: os passes têm exatamente o nome da imagem, mesmo no Linux com nomes que não são UTF-8. **Sobrescrita**: o "Salvar como" do sistema confirma só `nome.png`; os arquivos dos passes com o mesmo nome base são **substituídos sem nova pergunta** e a mensagem final diz quantos foram. **Exportar sem passes por cima de uma exportação com passes**: escolha documentada: os passes antigos **não são apagados** (o programa não apaga arquivos do usuário), mas a mensagem final **avisa** que eles existem e que não são desta imagem; quem junta os arquivos para a IA deve conferir a `largura` e a `altura` do `-medidas.json` com a imagem. **"Parar"** vale a qualquer momento (inclusive com um bloco só) e, cancelada, o app não grava nada. **Falha na thread**: uma guarda com `Drop` zera o estado "Exportando…" por qualquer caminho e um `catch_unwind` mostra o erro na faixa (o dispositivo do Slint não tem tratador de erros do wgpu, e a falta de memória a 4K numa integrada vira pânico sem isso). Variáveis só de compilação de teste: `AXIORDOS_TESTE_IMAGEM=abrir|exportar`, `_TAMANHO`, `_PASSES`, `_SAIDA`. A qualidade da exportação é a imagem final com o resto das opções da vista (hora do sol, norte).

### Testes (e se reprovam sem a função)

Unitários: blocos e margens, tamanhos e limites, codificação de profundidade e de normal, PNG (chunks, CRC), classificação, grupos, contornos, JSON (escrita e leitura), medidas, janela, memória. De GPU (`tests/exportacao_gpu.rs`): ids = passe de seleção; passes alinhados à imagem de cor; profundidade e normais contra a interseção raio-plano analítica; determinismo byte a byte (duas renderizações, dois `Renderizador`, PNG); modos antigos iguais antes e depois de exportar em blocos; erros de tamanho; JSON da cozinha; blocos contra imagem inteira (navegação e final, com o controle sem margem); protótipo. Cada teste foi conferido **reprovando** com a função sabotada (as três sabotagens da revisão nas medidas do móvel: largura e altura trocadas no JSON, caixa do móvel no mundo em vez de no próprio sistema e a largura do retângulo sem o `+ 1`, reprovam agora os testes `movel_girado_tem_no_json_as_medidas_do_movel`, `o_retangulo_e_a_caixa_exata_dos_pixels_do_id` e `decoracao_com_nome_de_movel_nao_entra_no_grupo_dele`; o cancelamento com a chamada final do progresso ignorada, os alvos de tela sem soltar e o bloqueio dos vãos desligado também): degrau da profundidade, y da normal (na CPU e no shader), classificação da chapa, id da máscara deslocado, janela sem deslocamento, ids desalinhados, contador estático (determinismo), janela do último bloco vazando para o desenho comum e a margem zero. Os testes de GPU novos da revisão: móvel girado de ponta a ponta, nomes repetidos (móveis, decorações e decoração com nome de móvel), vãos da cozinha, "Parar" em cada chamada do progresso, soltura dos alvos, escopo de erro do wgpu e mais de 255 grupos; no app, a gravação atômica e o pânico na thread.

### O que não entrou e limitações (pendências)

- **Os passes não têm antialiasing** (de propósito: ids exatos); a imagem final tem.
- **As sombras são refeitas por bloco** (e a 4K em blocos o custo é 7 a 8 vezes o da imagem inteira); guardar os mapas entre blocos (as cascatas não mudam) e reduzir a margem do GTAO nos blocos são as otimizações óbvias, não feitas.
- **Passes em cenas com espelho planar e vidro**: os passes mostram a geometria e o material do **primeiro** objeto na linha de visão (o vidro aparece como o vidro, sem o que está atrás; o espelho como uma superfície, sem o reflexo). É o que serve para ids e máscara; para a IA, o vidro como "livre" ou "travado" depende da regra acima.
- **A profundidade satura em 65,5 m** e a escala de 1 mm é fixa; uma cena muito maior (uma rua) não cabe sem mudar a escala (subir a versão do JSON).
- **O limite de 3840 px** vale para os dois lados; 8K ficou para uma decisão de produto (memória).
- **A faixa de andamento fica sob as abas**, não no rodapé do programa (a barra de status de baixo é da fita métrica); a exportação não tem prévia nem ajuste de câmera próprio (usa a vista atual).
- **Vãos e móveis girados**: as medidas do móvel vêm do quadro dele e são testadas de ponta a ponta com móveis girados; os **vãos** usam a caixa do mundo (alinhada aos eixos) e saem `aproximado` para um móvel girado fora de 90 graus (ver "Vãos").
- **Altura máxima com textura de 2048**: 3276 px na imagem final (3246 com FXAA); ver "Imagem em blocos".
- **Parar** não interrompe um desenho já enviado à GPU (o cancelamento vale no ponto seguinte), e nenhuma exportação é dividida em envios menores (o TDR de 2 s do Windows numa UHD 620 não foi medido).
- **Não medido**: Intel UHD 620 / Iris Xe e as GPUs do alvo; o tempo e a memória aqui são do lavapipe (CPU).
- **cv2 ausente**: `conferir.py` e `analisar.py` do protótipo não foram executados.

## Igualdade de bytes entre GPUs

Garantida **no lavapipe** (mesma cena e opções, mesmos bytes, entre duas renderizações e entre dois `Renderizador`). **Entre GPUs diferentes não se exige igualdade de bytes**: o arredondamento de ponto flutuante, a filtragem e a precisão de `f16` mudam de um driver para outro. Os testes que comparam números usam tolerâncias.

## Limitações conhecidas

- **Sem iluminação global.** Só o sol direto e a luz do céu (IBL); a luz que quica nas paredes não existe. A luz de ambiente do céu não sabe se o ponto está dentro de um cômodo: o GTAO escurece cantos, mas um ambiente fechado vê "o céu inteiro" pelo IBL. É o ponto principal para melhorar o realismo de interiores (ver "PR 2" e "além do PR 4").
- **Janelas e sol.** O sol entra onde a geometria deixa (as sombras são reais), mas a luz do céu não é recortada pela janela.
- **HDR embutido: o sol dele é recortado.** O disco solar do `.hdr` passa de 30 mil nits e é limitado (`BRILHO_MAXIMO_AMBIENTE`) antes do IBL; o sol "de verdade" vem da luz direcional do `OpcoesSol`, que o usuário tem de alinhar com o sol do HDR à mão (no embutido: azimute 36 graus, altura 10 graus). Não há ainda um auxiliar que ache a direção do sol no HDR.
- **O Preetham é mais escuro e menos azul que um céu real** perto do horizonte; vale como luz, não como foto.
- **Peter-panning residual.** O viés no receptor (alguns texels da primeira cascata) é invisível a 1080p em chapas de 15 mm, mas pode aparecer em vistas muito próximas das cascatas distantes.
- **Texturas, luzes, vidro e espelho**: entraram no PR 2, com as limitações da seção "PR 2".
- **Seleção/contorno no Realista**: usa o passe de ids antigo; não foi refeito para o look realista.
- **Imagem final no app**: o PR 3 trouxe o botão "Exportar imagem" (a vista continua na qualidade de navegação; a imagem final é gerada só na exportação).
- **Limite de 2048 nos recursos do Realista**: os alvos de tela seguem o tamanho da vista (que no app pode ir até o limite de textura da GPU, 16384 nas placas comuns), mas o mapa de sombra e a equirretangular do céu ficam em até 2048 de lado. No navegador (WebGL2) e nos testes o limite do dispositivo é 2048 e uma vista maior que isso não cabe no desenho comum; **a exportação do PR 3 resolve isso desenhando em blocos** (seção "PR 3").

## Para o PR 4 (navegador / WebGL2): formatos de ponto flutuante como alvo

Os alvos `Rgba16Float` (cor HDR e acúmulo) e `R16Float` (GTAO), e a mistura aditiva em `Rgba16Float` do acúmulo, só são alvos de desenho no WebGL2 se a extensão `EXT_color_buffer_float` (ou ao menos `EXT_color_buffer_half_float`) existir. Ela é comum, mas não é garantida (no wgpu-hal 30, `gles/adapter.rs`, `R16Float` e `Rgba16Float` só ganham `RENDER_ATTACHMENT` com uma delas). `EXT_float_blend` só seria preciso para mistura em 32 bits, que o Realista não usa (a `Rgba32Float` da tabela de materiais só é lida com `textureLoad`). No PR 4, antes de criar os alvos, conferir `adapter.get_texture_format_features(formato).allowed_usages` para `RENDER_ATTACHMENT` e, se faltar, cair no modo de compatibilidade (sem GTAO e com alvo de 8 bits). Também no PR 4: a textura de sombra de 2 camadas e a vista `D2Array` precisam ser testadas num adaptador GL de verdade (aqui só há Vulkan).

**O gerador de texturas na GPU não funciona no backend GL/WebGL2 do wgpu (achado da revisão do PR 2; não corrigido no PR 2).** Cada passe de mipmap do gerador (`texturas/gpu.rs`) amostra `vista(textura, camada, n - 1)`: uma vista `D2` de **uma camada** de um array 2D. No wgpu-hal 30, backend GLES, a vista não cria um alvo novo (`gles/device.rs`, "TODO: use map_view_dimension"), o bind group registra "Unable to create a sampled texture binding for non-zero array layer ... implementation problem of wgpu-hal/gles backend" e a heurística de alvo errado acusa que a textura é `TEXTURE_2D_ARRAY` e o shader declara `sampler2D`. No GL, então, os níveis 1.. de **todas** as camadas, inclusive as das fotos, sairiam de uma textura incompleta (preta) ou da camada 0; o caminho antigo, que copiava da CPU, funcionava no GL. Os **limites** do `downlevel_webgl2` valem (2 alvos MRT, `Rgba8Unorm`/`Rgba8UnormSrgb` renderizáveis e filtráveis, 1 textura e 1 uniforme por passe do gerador, 13 texturas no passe principal), mas o **backend** GL tem esse defeito de implementação. **Não afeta o app de desktop de hoje**: o Slint pede backends sem GL (Vulkan, DX12 e Metal têm vistas de camada de verdade). Não foi reproduzido (sem libEGL no ambiente de teste); a conclusão vem da leitura do wgpu-hal. **Correção barata, sem limite novo, para o PR 4:** no passe de mip, ligar o array **inteiro** como `texture_2d_array` (vista `D2Array`, `base_array_layer` 0, todas as camadas, só o nível `n - 1`), passar a camada num uniforme e ler com `textureLoad(t, xy, camada, 0)`; o alvo continua sendo a vista de uma camada e um nível (o GLES aceita, `framebufferTextureLayer`); o laço de realimentação fica de fora porque o wgpu-hal põe `TEXTURE_BASE_LEVEL`/`MAX_LEVEL` em `n - 1` e o nível desenhado é `n`. Testar num adaptador GL de verdade.

## O que fica para os PRs seguintes

- **PR 3**: entregue (seção "PR 3"); as pendências dele estão em "PR 3 > O que não entrou e limitações".
- **PR 4**: simplificação de malhas pesadas e modo de compatibilidade (sem GTAO e com sombra mais simples, para GPUs fracas e navegador), incluindo os alvos de ponto flutuante do WebGL2 (seção acima) e o reflexo planar e as luzes nesse modo, e o gerador de texturas no backend GL (a vista de uma camada do passe de mip; ver a seção acima).
- **Pendências do PR 2** (listadas na seção "PR 2", em "O que não entrou e limitações").

## Dúvidas que ficaram e o caminho escolhido

- **Cubemap do IBL calculado na CPU versus GPU.** Escolhida a CPU (determinismo e sem compute). Se o tempo de refazer o céu incomodar numa GPU fraca, um PR futuro pode mover o pré-filtro para passes de fragmento.
- **Hora padrão e lugar.** São Paulo, 20/03/2026 15h, só como ponto de partida; a cozinha de teste usa 15h30.
- **EV padrão 13.** Para o céu procedural de dia visto de fora ou por uma janela. Ao ar livre ao sol pleno, a regra do "sunny 16" dá EV 15; um interior com o sol entrando pela janela pede 12 a 13 (a cozinha de teste usa 12,5); o HDR embutido a EV 11,5 fica bom (capturas). Os textos de `opcoes.rs` e desta seção dizem o mesmo.
