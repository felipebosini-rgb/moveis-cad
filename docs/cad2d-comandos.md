# CAD 2D: comandos da aba Planta (cola para o Felipe)

Na aba **Planta** é só digitar: as letras vão para a **linha de comando** (embaixo da tela), como no
AutoCAD. Não precisa clicar na linha antes. A linha mostra o que o comando pede, com as opções entre
colchetes `[Desfazer/Fechar]` e o valor de agora entre `< >`.

## Como usar a linha

| Tecla | O que faz |
|---|---|
| Letras e números | escrevem na linha de comando (maiúscula ou minúscula, com ou sem acento) |
| **Enter** ou **Espaço** | manda a linha; com a linha vazia, **repete o último comando** (Espaço vale como texto só quando o pedido é um texto livre) |
| **Botão direito** do mouse | é o Enter |
| **Esc** | cancela o comando ou o gesto em andamento; sem comando nem gesto, limpa a seleção (na aba Planta, também a seleção do modelo, como a parede selecionada) |
| Seta para cima / para baixo | passeia pelo histórico dos comandos digitados |
| Letra da opção (a maiúscula de `[Desfazer]`, por exemplo `D`) | escolhe a opção do pedido |
| Coordenadas | `3000,0` (absoluta), `@3000,0` (relativa ao último ponto), `@3000<90` (distância e ângulo), ou só um número com o mouse apontando a direção (distância direta) |
| **F3** | captura de pontos (OSNAP) |
| **F7** | grade |
| **F8** | ORTO |
| **F9** | salto (SNAP) |
| **F10** | POLAR |
| **F11** | rastreamento (OTRACK) |
| **F12** | entrada dinâmica (os campos perto do cursor; só mostram, não aceitam digitação ainda) |
| **Ctrl+Z / Ctrl+Y** | desfazer / refazer (um comando = um passo). Dentro de um comando de vários passos (deslocar, aparar...), Ctrl+Z ou a opção `Desfazer` só desfazem o que **aquele comando** gravou, mesmo que a barra ou a vista 3D tenham desfeito algo no meio |
| **Ctrl+A** | seleciona tudo |
| **Delete** | apaga a seleção (linha vazia) |
| **Ctrl+W** | na planta, passa pelos objetos sobrepostos (ciclo de seleção); na vista 3D continua fechando o projeto |
| **Ctrl+N / O / S / Shift+S** | novo, abrir, salvar, salvar como (valem nas duas abas) |

Mouse na planta: o esquema escolhido na primeira abertura vale (AutoCAD: botão do meio desloca, roda
dá zoom no cursor, duplo clique do meio enquadra tudo; SketchUp: o dele). Botão esquerdo: marca o ponto
(já com a captura) ou seleciona, e arrastar sobre um objeto selecionado pega a alça. O ponto de
instalação se move arrastando: selecione-o antes e arraste pelo símbolo (o de parede corre pela
própria parede; o de piso e de forro anda dentro do cômodo). Com `M` ele também se move.

## Desenhar

| Apelido | Comando | O que pede |
|---|---|---|
| `L` | Linha | Primeiro ponto, depois Próximo ponto `[Desfazer]` (Enter termina) |
| `PL` | Polilinha | Ponto inicial, Próximo ponto `[Arco/Fechar/Desfazer]` |
| `C` | Círculo | Centro `[3P/2P]`, depois o raio |
| `A` | Arco | Primeiro ponto `[Centro]`, segundo ponto `[Centro/Fim]`, ponto final |
| `REC` | Retângulo | Primeiro canto `[Concordância]`, outro canto `[Dimensões]` |
| `T` (`DT`) | Texto | Ponto inicial, altura, ângulo, o texto |
| `MT` | Texto em várias linhas | Primeiro canto, canto oposto `[Altura/Largura]`, o texto |
| `PO` | Ponto | O ponto |
| `D` (`DLI`) | Cota linear | Origem da 1ª linha de extensão, origem da 2ª, posição da linha de cota |
| `DAL` | Cota alinhada | O mesmo, na direção do segmento |
| `H` | Hachura | Os contornos fechados |

## Editar

| Apelido | Comando | O que pede |
|---|---|---|
| `M` | Mover | Objetos (Enter), ponto base `[Deslocamento]`, segundo ponto. O ponto de instalação anda na parede dele (para fora dela, recusa) ou no piso e no forro (para fora do cômodo, recusa) |
| `CO` (`CP`) | Copiar | Objetos, ponto base `[Deslocamento/mOdo]`, segundo ponto (repete até Enter) |
| `RO` | Girar | Objetos, ponto base, ângulo |
| `SC` | Escalar | Objetos, ponto base, fator (recusa se algum objeto passaria de 1e9 mm) |
| `MI` | Espelhar | Objetos, os dois pontos da linha, "apagar os originais?" |
| `AR` | Arranjo | Objetos, tipo (retangular ou polar), contagens e espaçamentos |
| `E` | Apagar | Objetos (Enter) |
| `TR` | Aparar | Arestas de corte (Enter), objetos a aparar (Shift estende) |
| `EX` | Estender | Arestas limite (Enter), objetos a estender (Shift apara) |
| `O` | Deslocar (offset) | Distância, objeto, lado |
| `F` | Concordar | Raio, os dois objetos |
| `CHA` | Chanfrar | Distâncias, os dois objetos |
| `S` | Esticar | Janela de cruzamento, ponto base, segundo ponto |
| `BR` | Quebrar | Objeto, primeiro e segundo ponto de quebra |
| `LEN` | Alongar | Objeto, valor, ponta |
| `J` | Unir | Objetos |
| `X` | Explodir | Objetos |
| `DR`, `TOFRONT`, `TOBACK` | Ordem de desenho | Objetos, para frente ou para trás |
| `MA` | Igualar propriedades | Objeto de origem, objetos de destino |
| `LA`, `COL`, `LT` | Camada, cor, tipo de linha | Objetos, depois o nome |

## Arquitetura (Axiordos)

| Apelido | Comando | O que pede |
|---|---|---|
| `PAR` | Parede | Ponto inicial da parede `[Espessura/Altura]` (vale `<espessura x altura>`), depois Próximo ponto `[Fechar/Desfazer]`. Dá para digitar `@3000,0`. |
| `ABR` | Abertura (porta, janela, vão) | "Clique na parede" `[Tipo/Largura/Altura/Peitoril/Giro]`, vale `<porta 800 x 2100>`; o lado do clique decide para onde a porta abre |
| `PTO` | Ponto de instalação | Pede `[Tipo/Altura]` e o clique. Tomadas, dados, TV e esgoto nascem na parede ou no piso do cômodo; interruptores, luz de parede, arandela, ar-condicionado, água, gás e registros só na parede; luz de teto no forro; ralo no piso. Altura em branco sai "A DEFINIR". Repete até Enter ou Esc. |
| `COMANDA` (`CMD`) | Comanda | Com um interruptor (ou interruptor paralelo) selecionado, liga as luzes às teclas dele. Pede `[Tecla]` (a letra, ou `N` para tecla nova) e depois os cliques nas luzes; cada clique que muda algo é um passo de desfazer. Só com a planta gerada na tela e a instalação Luz. Detalhes em `docs/especificacoes/planta-luz-forca.md`. |
| `LIGAR` (`LIG`) | Ligar | Dois cliques em pontos de instalação (Luz, Força ou Dados e TV) criam um eletroduto entre eles; depois pede o próximo par até Enter ou Esc. Ctrl+Z com o primeiro ponto escolhido solta esse ponto; sem ele, desfaz o último eletroduto criado neste comando. Detalhes em `docs/especificacoes/planta-luz-forca.md`. |

Limites (mm): espessura 10 a 2000; altura da parede 100 a 20 000; cada parede de 10 a 100 000 de
comprimento; abertura com largura e altura de 50 a 10 000 e peitoril de 0 a 10 000, e **peitoril +
altura não passam da altura da parede**. Fora disso o comando recusa e diz o limite. **Só valem com a
Planta ou o Desenho livre na tela**; a abertura só procura parede entre as da planta mostrada, e a
parede nova entra no primeiro ambiente do nível mostrado.

**Elevação, corte e detalhe são somente leitura:** nelas não se desenha, edita nem constrói (o
comando é recusado com uma mensagem); dá para olhar, dar zoom, deslocar e desfazer/refazer. Para
desenhar ou cotar, escolha **Planta** ou **Desenho livre** no seletor.

## Vista, desfazer e modos

| Apelido | Comando |
|---|---|
| `Z` | Zoom (janela, tudo, extensão) |
| `P` | Deslocar a vista (pan) |
| `U` / `REDO` | Desfazer / refazer |
| `SELECT`, `SELECTALL` | Selecionar (W, C, ALL, L, P, R, A, U) / selecionar tudo |
| `ORTHO`, `POLAR`, `OSNAP`, `GRID`, `SNAP`, `OTRACK`, `DYN` | ligam e desligam os modos (os mesmos botões da barra de modos) |

Os nomes inteiros também funcionam, em inglês ou em português (`LINE`, `LINHA`, `MOVE`, `MOVER`,
`PAREDE`, `ABERTURA`...), com ou sem acento e com `_` na frente (`_LINE`).

## Botões

A faixa **PLANTA 2D** (e a paleta da esquerda) chama os mesmos comandos pelo mesmo caminho da linha de
comando: o botão `L` é o mesmo que digitar `L` e Enter. Os que precisam de seleção (mover, copiar,
girar, apagar...) ficam apagados enquanto nada está selecionado. A barra de modos mostra ORTO,
POLAR, CAPTURA, GRADE, SALTO e DIN ligados ou desligados.

## Ainda não existe

`DIST` (medir distância), menu do botão direito sem comando, digitar nos campos da entrada dinâmica,
`PEDIT`, criar um **ambiente** pela tela (a planta pede um ambiente já existente no projeto).
