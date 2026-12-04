# Estilo Maquete

Aprovado pelo Felipe em 4 de dezembro de 2026 (PR #9).

Origem: as telas de design do Axiordos Arq (https://claude.ai/artifact/BhvzvGvpwiZJYpQsDaKSUR), nas miniaturas da biblioteca e dos projetos e na tela de render. O Felipe gostou desse visual e pediu que ele virasse um modo de ver os projetos.

## O que é

É um jeito de desenhar o 3D que parece maquete ou ilustração:

- cada face tem uma cor lisa;
- os lados do móvel têm poucos tons fixos, um pouco mais claros ou mais escuros conforme o lado;
- as arestas levam um traço escuro, e o contorno de fora do móvel é mais grosso;
- não há textura, reflexo nem sombra calculada.

É o modo que o programa usa para **ver** o projeto. Não serve para fotografia realista.

## Onde aparece

1. **Modelador**: um quinto modo de vista, `ModoVista::Maquete`, ao lado dos quatro que já existem (sombreado, sombreado com arestas, raio X e só arestas).
2. **Miniaturas**: os cartões da tela inicial e da biblioteca de móveis. São desenhados pelo mesmo `Renderizador`, fora da tela, em 320 × 240, com câmera isométrica.
3. **Tela de render**: os estilos "Maquete" e "Esboço" saem direto deste modo, sem esperar render. O estilo "Realista" fica para outra etapa.

Proposta: o modo Maquete fica como padrão nas miniaturas e no modo apresentação. No modelador, o padrão continua o sombreado com arestas, e o Maquete pode ser escolhido no menu Vista.

## Regras visuais

### 1. Tons por lado, não luz contínua

Hoje o `fs_cor` (`crates/vista3d/src/shader.wgsl`) calcula o brilho de forma contínua (`0.30 + 0.20 * ceu + 0.50 * difusa`). No Maquete o brilho vem em degraus. Cada face cai em uma de quatro faixas, e a cor do material (em sRGB) é multiplicada pelo fator da faixa:

| Faixa | Como decidir | Fator |
|---|---|---|
| Mais iluminada | `difusa >= 0,55` | 1,00 |
| Meio | `0,20 <= difusa < 0,55` | 0,94 |
| Contra a luz | `difusa < 0,20` | 0,88 |
| Por baixo | `n.z < -0,5` (vence as outras) | 0,84 |

- Faces paralelas recebem sempre o mesmo tom. Por isso uma caixa mostra no máximo três tons ao mesmo tempo.
- O Maquete usa uma luz própria, presa à cena e não à câmera: `normalize([-0.15, -0.85, 0.50])` (constante `LUZ_MAQUETE` em `maquete.rs`). Assim, girar a vista não faz os tons piscarem, e a frente (−Y) fica no degrau 1,00, o topo no 0,94, os lados no 0,88 e a face por baixo no 0,84, como na tabela "Cores de referência" da tela de design. Os outros quatro modos continuam com a luz de antes (`[-0.45, -0.6, 0.8]`). **Decisão do Felipe (4/12/2026): a frente é a face mais clara.** A primeira versão da especificação mantinha a luz de hoje, o que deixava o topo no degrau mais claro e a frente 0,003 abaixo do limite.
- Os fatores ficam perto de 1, para a cor do material continuar reconhecível. O MDF branco fica branco, e não cinza.

### 2. Traço

| Linha | Quando | Espessura (tela 1080p) | Cor |
|---|---|---|---|
| Aresta de vinco | ângulo entre faces ≥ `ANGULO_ARESTA_GRAUS` (30°), a mesma regra de hoje | 1 px | cor da face escurecida para 55% |
| Silhueta | borda entre um objeto e outro objeto ou o fundo, tirada da imagem de id | 2 px (3 px no Esboço) | `#4a443b` |
| Aresta de porta e gaveta | divisão entre frentes vizinhas | 1 px | igual à aresta de vinco |

- O traço da aresta acompanha a cor da face, e não usa o `COR_ARESTA` fixo (`[38, 38, 46]`). Fica escuro no granito e suave no MDF branco. Isso dá o aspecto de "desenho".
- A silhueta pode reaproveitar o passe de contorno de seleção (`fs_contorno`, que já lê marcas por id): onde o id do vizinho é diferente, pinta a silhueta.
- O contorno de seleção laranja continua por cima de tudo, como hoje.

### 3. O que não entra

- Sombra projetada, reflexo, textura de material, brilho especular.
- Uma sombra suave de contato no piso fica para depois, porque ajuda a "assentar" o móvel. Não faz parte da primeira versão.

### 4. Fundo

Creme `#f7f2e9` (paleta Petróleo e creme), no lugar do cinza frio atual `[236, 238, 242]`. Nas miniaturas o fundo é `#e2dacb`, para o móvel branco destacar.

## Variantes

O Maquete tem três paletas. A troca entre elas fica no menu Vista e na tela de render.

| Variante | Faces | Traço | Piso e paredes |
|---|---|---|---|
| **Colorida** (padrão) | cor do material (`cor_da_chapa`), com os tons por lado | aresta de vinco + silhueta | piso `#b99b76`, parede `#ece5d8` |
| **Branca** (maquete de papel) | todas `#ffffff`, com os tons por lado | traço `#a8a8a2`, silhueta `#8f8f8a` | piso `#dcdcd8`, parede `#f2f2f0` |
| **Esboço** | todas `#fffdf8`, sem tons | traço `#1d2a2d` 1,5 px, silhueta 2,5 px | igual às faces |

O Esboço é quase o modo "só arestas" de hoje, só que com fundo de papel e traço mais grosso.

### Cores de referência da tela de design

Tirados da tela de render. Servem para conferir o resultado lado a lado:

| Peça | Colorida | Branca |
|---|---|---|
| Frente (mais iluminada) | `#fbfaf6` | `#ffffff` |
| Topo | `#f1ede5` | `#f6f6f4` |
| Lado | `#e5dfd3` | `#ebebe8` |
| Por baixo | `#d6cfc1` | `#e0e0dc` |
| Tampo granito | `#2e2f30` | `#d2d2ce` |
| Rodapé | `#6b665d` | `#c6c6c2` |
| Traço | `#8f8676` | `#a8a8a2` |

## Como entra no código

A sugestão é mudar só o pacote `vista3d` e a escolha do modo no `app`:

1. **`gpu.rs`**: `ModoVista::Maquete { variante: VarianteMaquete }`, com código 4 no uniforme. `VarianteMaquete` = `Colorida | Branca | Esboco`.
2. **`shader.wgsl`**: no `fs_cor`, um ramo para o modo 4 que escolhe o fator pela tabela da regra 1. Na Branca e no Esboço, a cor do vértice é trocada pela cor da variante.
3. **`montagem.rs`**: a cor de cada aresta passa a vir da face. Ou seja, escurecer para 55% a cor do triângulo vizinho, e não usar o `COR_ARESTA`.
4. **Silhueta**: um passe de tela cheia sobre a imagem de id, igual ao de contorno de seleção, valendo para todos os objetos.
5. **Miniaturas**: uma função `desenhar_miniatura(projeto, largura, altura) -> ImagemCor` que monta a cena, põe a câmera isométrica enquadrando a caixa do projeto e desenha no modo Maquete Colorida.

## Critério de pronto

- **Teste sem janela** (dispositivo wgpu sem tela, como os testes atuais): uma caixa de MDF branco no modo Maquete mostra no máximo 3 cores de face distintas, além do fundo e do traço.
- **Teste**: o pixel na borda da caixa contra o fundo tem a cor da silhueta.
- **Teste**: girar a câmera 10° não muda o tom de nenhuma face que continua visível.
- **Imagem de comparação**: a cozinha de exemplo desenhada nas três variantes fica salva em `docs/imagens/`, para conferir com a tela de design.
- Os outros quatro modos continuam iguais. Os testes atuais passam sem mudança.

## Fica para depois

- Sombra de contato no piso.
- Estilo "Realista" da tela de render (luz, reflexo, sombras).
- Traço com leve variação de espessura, "à mão".

## Notas da implementação (4 de dezembro de 2026)

Decisões tomadas ao implementar, para quem for mexer depois:

- **Silhueta por grupo, não por id de chapa.** Cada chapa é um objeto com id próprio; pintar
  silhueta onde o id muda deixaria um traço grosso em todas as juntas de um móvel. A imagem
  de id continua sendo a fonte, mas o shader consulta um número de grupo por id (as chapas de
  um móvel formam um grupo; cada decoração é um grupo), guardado nos bits altos da textura
  de marcas (`maquete::grupos_da_cena`). Assim só o contorno de fora do móvel é grosso, e a
  divisão entre portas e gavetas fica com o traço fino da aresta.
- **Traço da aresta pela face vizinha.** `montar_arestas` leva a cor do primeiro triângulo
  que usa a aresta; o shader a escurece para 55% (Colorida) ou troca pela cor fixa da
  variante. As linhas de anotação (fita métrica) têm alfa 0 nessa cor e nunca são recoloridas.
- **Espessuras.** A linha de GPU tem sempre 1 px: o traço do Esboço fica em 1 px (a
  especificação pede 1,5 px) e só a silhueta engrossa. O raio da silhueta é assimétrico, um
  para cada lado da borda (o lado do grupo maior, o "objeto", e o lado do menor, o fundo):
  Colorida e Branca usam 1 px e 1 px (silhueta de 2 px), o Esboço usa 2 px e 1 px (3 px). Um
  raio único de 1,5 px não serve: com o teste de distância do shader ele só acrescentaria as
  diagonais, e uma borda alinhada aos eixos sairia com 2 px, igual às outras variantes. Os
  raios crescem com a altura da imagem acima de 1080 linhas. Constantes `RAIO_SILHUETA_*` em
  `maquete.rs`; o teste `maquete_pixel_da_borda_contra_o_fundo_e_a_silhueta` confere pixel a
  pixel.
- **Piso e paredes** das variantes ainda não existem na cena (só há chapas e decorações), então
  a tabela de piso e parede não foi implementada.
- **Tons.** Os limites seguem a tabela da regra 1 e **vêm do uniforme**: o shader lê
  `limites.x` (`LIMITE_ILUMINADA`), `limites.y` (`LIMITE_CONTRA_A_LUZ`) e `limites.z`
  (`LIMITE_POR_BAIXO`), preenchidos a partir das constantes de `maquete.rs`, e a direção da
  luz do Maquete vem de `luz_maquete` (`LUZ_MAQUETE`). Trocar uma constante muda o shader e o
  teste puro `indice_do_tom` juntos; um teste de unidade confere que o ramo Maquete do shader
  não tem esses números escritos à mão. Com a luz própria do Maquete, na isométrica do editor
  (olho em +X, −Y, +Z) a frente (−Y) fica no degrau 1,00 (difusa 0,85), o topo no 0,94 (0,50)
  e o lado (+X) no 0,88, e as folgas até os limites são largas (a menor é 0,05), então girar um
  móvel poucos graus não faz o tom pular de degrau.
- **Fundo.** `OpcoesDesenho::fundo` continua valendo em todos os modos (o padrão do pacote
  segue o cinza antigo, os testes dos outros modos não mudaram). O programa passa o creme
  `#f7f2e9`; `desenhar_miniatura` usa `#e2dacb`.
- **Miniatura.** `Renderizador::desenhar_miniatura(projeto, largura, altura)` usa câmera
  paralela isométrica enquadrando os vértices da cena, e devolve ao renderizador a cena e os
  alvos do quadro anterior (textura de cor, imagem de id e tamanho): logo depois da miniatura,
  `tamanho()` e `ler_id_em` valem para o último quadro da janela. Imagens de comparação:
  `docs/imagens/maquete-*.png` e `miniatura-cozinha.png`, geradas pelo teste
  `imagens_de_comparacao_da_cozinha_de_exemplo` (em `crates/editor/tests/imagens_maquete.rs`,
  porque o projeto de exemplo é do `editor`; assim o `vista3d` não precisa depender dele nem
  nos testes). Com `AXIORDOS_GRAVAR_IMAGENS_DOCS=1` o teste também grava em `docs/imagens/`;
  os arquivos de lá foram recomprimidos sem perda (paleta de cores).
