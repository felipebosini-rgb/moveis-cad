# Render Realista (PR 1 e PR 2 da fase A, "Realista rápido")

Origem: o plano de render próprio do Axiordos Arq. O PR 1 entregou o modo de vista **Realista**, que desenha o projeto com luz física, sol com hora do dia, céu, sombras, oclusão de ambiente e curva de tom, tudo em wgpu 30, sem ray tracing e sem recursos opcionais do adaptador. O PR 2 (seção "PR 2", mais abaixo) acrescenta texturas com veio, luzes artificiais, vidro e espelho. Estado: implementado na branch `claude/project-thread-gaebxx`, para revisão.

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
- **Texturas geradas (sem arquivos baixados).** Ruído de valor **periódico** (a textura repete sem emenda) e mipmaps **em luz linear**. Cada padrão gera cor (sRGB), rugosidade (no canal alfa; 128 = a rugosidade do material) e mapa de normais. **São geradas na GPU**, só com passes de fragmento (`texturas/gerador.wgsl`, `texturas/gpu.rs`: cor e altura em MRT, normais por diferenças centrais com volta, mipmaps por média 2x2, uma textura por comando, sem compute nem buffers de armazenamento e sem cópia grande na RAM); o gerador em Rust (`texturas/geradas.rs`) ficou como referência dos testes (a GPU confere com ele, no máximo 1 nível de diferença). Determinísticas: mesma semente, mesmos bytes **no mesmo dispositivo e driver** (entre GPUs não se exige igualdade de bytes). O conjunto de arrays que sai de uso (trocar de qualidade ou de cena) fica guardado na GPU, até o maior orçamento entre a qualidade atual e as predefinidas (`MemoriaRealista::texturas_guardadas`), e volta sem gerar nada. Sem textura com relevo (só fotos) o array de normais é de 1 x 1. A fibra da madeira e o hash do laminado dependem do lado (limitado por `lado/3`): a navegação não é uma prévia fiel dos mesmos pixels da imagem final. O lado (64 a 2048) vem da qualidade (1024 na navegação, 2048 na imagem final) e **cai sozinho** até a memória de texturas caber no orçamento (`orcamento_texturas_mib`: 128 MiB na navegação, 384 na imagem final); o mesmo lado quadrado vale para todas as camadas.
- **Foto do catálogo.** `Material.textura` decodificada com a crate `image` (PNG e JPEG; limites de 8192 por lado e 384 MiB de pixels decodificados), reduzida para no máximo 2048 (a decodificação lê as dimensões pelo cabeçalho e reduz em fluxo, linha a linha, sem pico de RAM) e ganha os mipmaps na GPU; a orientação EXIF é ignorada; o tamanho físico padrão é **a chapa inteira**. Imagem ilegível, grande demais ou vazia **cai na cor do material e avisa** (`Renderizador::avisos_realista`), sem pânico.
- **Veio da chapa.** `MalhaMundo` ganhou UV em mm no sistema local da peça (`u` ao longo do veio). `Chapa::veio` escolhe o eixo local do veio (`Indiferente` vale X); as bordas (fita) levam o veio contínuo da face vizinha. O shader divide o UV pelo tamanho físico da textura e usa `textureSampleGrad` (derivadas calculadas em fluxo uniforme). A normal vem do mapa com referencial tangente calculado das derivadas do UV (sem tangentes por vértice); a geométrica segue valendo para o viés da sombra.
- **Luzes artificiais** (`OpcoesRealista.luzes`, `Luz`): pontual, spot (abertura total, suavidade) e fita de LED (segmento com direção de emissão), em **lúmens** (lm/m na fita; ou watts com a eficácia em lm/W, 100 por padrão para LED) e **temperatura de cor em kelvin** (Krystek 1985, com a curva de Planck). Fotometria real: lúmens para candelas (pontual `lm / 4pi`; spot `lm / (2pi (1 - cos(meio-angulo)))`, com a **abertura = o ângulo em que a intensidade cai a 50 %** (convenção de catálogo e IES; o perfil é um smoothstep curto no cosseno, centrado nesse ângulo, e o fluxo nominal se conserva, testado)), `E = I cos / d^2` em lux, **a mesma escala do sol**. O alcance é onde a luz cai a um **limiar de iluminância que acompanha a exposição** (`limiar_para_ev`; de noite alcança longe, de dia menos; limitado a 50 m), com uma janela suave nos últimos 20 %. A fita é a **integral analítica** da linha (Lambert, `J0 = fluxo por metro / pi`; sem as manchas regulares de um número fixo de amostras) mais o especular por ponto representativo. Até 1024 luzes por quadro (as mais intensas).
- **Luzes por região da tela, na CPU.** Cada luz entra na lista das regiões de 32 x 32 px que o volume da luz (esfera de alcance; nos spots, o cone) toca, e a lista de cada região é **ordenada e cortada pela contribuição local** (estimativa I/d² da luz à região; máximo de 64 por região; o que passa disso é contado e descartado), de modo que num apartamento com mais de 120 spots cada região guarda as luzes que de fato a iluminam. Cada espelho planar tem a **própria grade**. A tabela de luzes (`Rgba32Float`, 4 texels por luz), a grade de regiões (`R32Uint`: `deslocamento << 8 | quantidade`) e a lista de índices (`R16Uint`) são **texturas lidas com `textureLoad`** (sem buffers de armazenamento, sem compute: vale no `downlevel_webgl2`). O shader soma só as luzes da região do pixel.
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

A 1920x1080 (lavapipe, CPU, só referência; arquivo `/mnt/project-files/render-realista/pr2-bench-lavapipe-1080p.txt`; 3 quadros parados, 4 núcleos; a memória é a alocada, igual à estimada):

| Cena | Qualidade | Média | Memória | Texturas | Luzes | Espelho |
|---|---|---|---|---|---|---|
| Cozinha de dia (sem luzes) | Navegação | 390 ms | 114,0 MiB | 53,3 MiB | 0,02 MiB | 0 |
| Cozinha de dia (sem luzes) | Imagem final | 1129 ms | 326,2 MiB | 213,3 MiB | 0,02 MiB | 0 |
| Cozinha à noite (fita + 2 spots) | Navegação | 419 ms | 116,3 MiB | 53,3 MiB | 2,3 MiB | 0 |
| Cozinha à noite (fita + 2 spots) | Imagem final | 1077 ms | 334,5 MiB | 213,3 MiB | 8,3 MiB | 0 |
| Sala do espelho | Navegação | 434 ms | 134,7 MiB | 32,0 MiB | 2,1 MiB | 9,9 MiB |
| Sala do espelho | Imagem final | 1536 ms | 289,1 MiB | 128,0 MiB | 8,3 MiB | 39,6 MiB |

Referência do PR 1 (cozinha sem texturas): 239 ms na navegação e 611 ms na imagem final; o PR 2 a leva a 351 e 1043 ms (as texturas e o mapa de normais custam amostragens por pixel, e o vidro do forno um passe a mais). A meta de memória (< 1 GB) está atendida nas três cenas. A de tempo (imagem final < 2 s) vale agora para o **primeiro quadro frio e a média**, e **em CPU só a média a atende**: o primeiro quadro frio da imagem final no lavapipe é de 2,7 s na cozinha de dia (era de 5,7 a 5,9 s com as texturas na CPU; a navegação, de 1,7 para 1,1 s), 2,4 s à noite e 2,4 s na sala do espelho, dos quais cerca de 1,3 s são a geração das texturas de 2048 emulada na CPU e cerca de 1,1 s o próprio quadro. A bancada só declara a meta de tempo atendida se os dois ficam abaixo; numa GPU de verdade o passe de geração é de ordem de grandeza menor, mas isso é estimativa, não medida. o número do Intel UHD / Iris Xe continua sem medida (a bancada do Windows precisa ser regenerada e rodada pelo Felipe). Maior consumo: as texturas de 2048 (213 MiB na imagem final da cozinha, dentro dos 384 MiB do orçamento; 5 texturas de cor e 5 de normais com mipmaps). Na máquina fraca, `lado_textura` e `orcamento_texturas_mib` reduzem isso sozinhos.

### O que não entrou e limitações (pendências)

- **Textura de decoração importada** (item 5 do brief). O importador de decoração não lê os bytes das imagens do arquivo, então não há o que decodificar; fica para quando o importador trouxer as imagens.
- **Ligação do editor e do app às fotos do catálogo.** `montar_com_imagens` recebe os bytes por recurso, mas o editor ainda não os mantém (hoje só chama `montar`, sem imagens): `Material.textura` funciona na API e nos testes, mas não chega ao app. Também faltam a interface das luzes (ponto, spot, fita) e a gravação delas no projeto.
- **Vazamentos de luz.** O sol e o IBL não conhecem o ambiente fechado (já era assim); pontuais e fitas não têm sombra, então atravessam paredes. Os spots só têm sombra até o limite da qualidade.
- **Vidro**: não projeta sombra, não aparece no reflexo do espelho, sem refração, a ordem entre vidraças é aproximada (ver acima).
- **Espelho**: só em perspectiva; no reflexo o sol usa as cascatas da câmera real (a sombra pode faltar em pontos que a câmera refletida vê e a real não); espelho sobre espelho reflete só o IBL; o fundo de uma chapa-espelho (plano paralelo a menos de 60 mm) não conta como outro espelho.
- **Custo do espelho**: um par de passadas (profundidade e sombreamento da cena) a mais por espelho visível e **por amostra do acúmulo**: na imagem final, 2 espelhos e 4 amostras são 16 passadas extras.
- **Luzes**: até 1024 por quadro e 64 por região de 32 px (as menos intensas somem em regiões muito cheias; `Agrupamento::regioes_cheias` conta quantas).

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
- **Imagem final automática no app**: ainda não. O app mostra a qualidade de navegação; a imagem final só sai pela API e pela bancada.
- **Limite de 2048 nos recursos do Realista**: os alvos de tela seguem o tamanho da vista (que no app pode ir até o limite de textura da GPU, 16384 nas placas comuns), mas o mapa de sombra e a equirretangular do céu ficam em até 2048 de lado. No navegador (WebGL2) e nos testes o limite do dispositivo é 2048 e uma vista maior que isso não cabe (vale para todos os modos). Para 4K (PR 3), usar as dimensões de textura do adaptador (como o Slint já pede) ou renderizar em blocos.

## Para o PR 4 (navegador / WebGL2): formatos de ponto flutuante como alvo

Os alvos `Rgba16Float` (cor HDR e acúmulo) e `R16Float` (GTAO), e a mistura aditiva em `Rgba16Float` do acúmulo, só são alvos de desenho no WebGL2 se a extensão `EXT_color_buffer_float` (ou ao menos `EXT_color_buffer_half_float`) existir. Ela é comum, mas não é garantida (no wgpu-hal 30, `gles/adapter.rs`, `R16Float` e `Rgba16Float` só ganham `RENDER_ATTACHMENT` com uma delas). `EXT_float_blend` só seria preciso para mistura em 32 bits, que o Realista não usa (a `Rgba32Float` da tabela de materiais só é lida com `textureLoad`). No PR 4, antes de criar os alvos, conferir `adapter.get_texture_format_features(formato).allowed_usages` para `RENDER_ATTACHMENT` e, se faltar, cair no modo de compatibilidade (sem GTAO e com alvo de 8 bits). Também no PR 4: a textura de sombra de 2 camadas e a vista `D2Array` precisam ser testadas num adaptador GL de verdade (aqui só há Vulkan).

## O que fica para os PRs seguintes

- **PR 3**: PNG até 4K (limites de dispositivo ou blocos) e passes para IA (cor, albedo, máscara, ids, profundidade, normais), imagem final automática no app.
- **PR 4**: simplificação de malhas pesadas e modo de compatibilidade (sem GTAO e com sombra mais simples, para GPUs fracas e navegador), incluindo os alvos de ponto flutuante do WebGL2 (seção acima) e o reflexo planar e as luzes nesse modo.
- **Pendências do PR 2** (listadas na seção "PR 2", em "O que não entrou e limitações").

## Dúvidas que ficaram e o caminho escolhido

- **Cubemap do IBL calculado na CPU versus GPU.** Escolhida a CPU (determinismo e sem compute). Se o tempo de refazer o céu incomodar numa GPU fraca, um PR futuro pode mover o pré-filtro para passes de fragmento.
- **Hora padrão e lugar.** São Paulo, 20/03/2026 15h, só como ponto de partida; a cozinha de teste usa 15h30.
- **EV padrão 13.** Para o céu procedural de dia visto de fora ou por uma janela. Ao ar livre ao sol pleno, a regra do "sunny 16" dá EV 15; um interior com o sol entrando pela janela pede 12 a 13 (a cozinha de teste usa 12,5); o HDR embutido a EV 11,5 fica bom (capturas). Os textos de `opcoes.rs` e desta seção dizem o mesmo.
