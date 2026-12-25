# Saída em G-code e arquivo de máquina (`.axmaq`)

Código: `crates/fabricacao/src/saida_gcode.rs`, `gcode.rs`, `conferidor.rs` e `arquivo_de_maquina.rs`.
O cadastro da mesa, das ferramentas e do corte está em `docs/perfil-de-maquina.md`.

**Estado: não validado em nenhuma máquina.** O programa confere que o texto faz a trajetória pedida. Se a
máquina entende o texto como se espera, só um teste nela diz.

## Como o programa sai

1. A trajetória da chapa é montada, igual para qualquer máquina (`trajetoria.rs`).
2. O gerador a escreve no dialeto do cadastro: cada linha é um modelo com variáveis entre chaves.
3. O conferidor, que não usa nada do gerador, lê o texto pronto como a máquina leria e o compara, corte a
   corte, com a trajetória. Não bateu: `IN003`, e nada sai.

Sai um arquivo por chapa, `cnc/chapa-01-NAO-VALIDADO.nc`. Uma chapa com erro segura todas, para um lote
incompleto não parecer completo.

## Na exportação

O G-code é mais uma saída do perfil (`identificacao.saidas.gcode`, ver `docs/perfil-de-maquina.md`). "Verificar"
traz os achados dele para a lista de sempre, e "Exportar" grava os `cnc/...` na mesma pasta da lista e das
etiquetas, com os mesmos bytes de `gcode_do_projeto`. O programa é montado uma vez só em cada exportação: os
achados que a travam são os dos arquivos gravados.

- Um erro do G-code segura só o G-code: o resto sai, e a tela diz "parcial". Os avisos que só interessam a ele
  (`FB022`, `FB024`, `GC001`, `GC002`) saem da lista junto.
- Furação não conferida (`FB009`) e os outros erros de usinagem seguram o G-code, como seguram o DXF.
- `GC001` e `GC002` pedem ciência um a um: "Dar ciência a todos" não os marca.
- O `resumo.txt` diz o material, a espessura e as ferramentas de cada arquivo, onde cada `GC001` acontece e o
  roteiro de teste abaixo, resumido. Se o G-code não saiu, diz por quê.

"Importar máquina…" e "Salvar máquina em arquivo…", na tela, leem e gravam o `.axmaq` (`maquina_no_perfil.rs`).

## A janela "Caminho da fresa"

"Ver caminho da fresa…", na linha "Máquina CNC" da exportação, mostra por onde a fresa anda em cada chapa, em que
ordem e com que ferramenta, antes de levar o arquivo à máquina. Abre com qualquer perfil que tenha máquina,
inclusive a de exemplo.

- **De onde vem.** `caminho_da_fresa::cena_do_caminho` (pacote `fabricacao`) monta a cena da mesma trajetória que vira
  G-code: contornos, operações na ordem da máquina, cortes, viagens, metros e tempo por ferramenta. A tela
  (`caminho_ui.rs`) só desenha.
- **Com erro.** `trajetorias_do_projeto` continua devolvendo a trajetória vazia. A janela lê a prévia parcial
  (`PreviaParaDesenhar`, só de dentro do pacote), que `saida_gcode` não recebe: a prévia nunca vira arquivo. As peças
  com erro ficam marcadas, os motivos têm o texto da conferência e a peça cuja operação falhou não tem caminho.
  Chapa que não cabe na mesa mostra só as peças. Sem plano de corte, só os motivos.
- **O tempo** é o de corte, pelos avanços do cadastro de ferramentas. Não conta viagens, trocas nem aceleração.
- **O que não aparece:** a subida à altura de troca, as linhas de começo e fim do programa, e a viagem até a primeira
  operação de cada ferramenta: no começo e depois de cada troca não se sabe de onde a máquina vem (pode ser do
  magazine, ou de onde as linhas de `fim_da_ferramenta` e `troca` a deixaram).
- **Largura.** A linha tem o diâmetro da ferramenta, com um mínimo para se ver: de longe, um furo de broca parece maior
  do que é.
- **Projeto ou perfil mudou:** a janela fecha, para não mostrar o caminho velho.
- **Teclado e roda** são só da janela enquanto ela está aberta: seta esquerda e direita andam nas operações, Esc
  fecha, e nada por baixo muda.
- **Saída G-code desligada no perfil:** a janela abre do mesmo jeito e diz "G-code desligado".

O desenho ajuda a conferir, mas não substitui o roteiro de teste abaixo.

## Códigos

| Código | O que é | Nível |
|---|---|---|
| `PF003` | Falta `maquina.gcode` no cadastro | Erro |
| `PF004` | Máquina sem troca automática e chapa com mais de uma ferramenta | Erro |
| `PF005` | Máquina de exemplo (`maquina.de_exemplo`): os números são inventados, e o G-code não sai | Erro |
| `FB023` | Um movimento passa do curso da mesa, no fim ou no meio de um arco | Erro |
| `IN002` | Erro interno do gerador | Erro |
| `IN003` | O conferidor recusou o programa: modelo de linha errado ou defeito do programa | Erro |
| `GC001` | Algo que o conferidor não sabe julgar: um código M que ele não conhece, M7, M8 ou M9, um modo que o programa não diz (G90, G21, G17, G40, G49, G80, G94), a origem (G54 a G59) dita só depois de andar ou trocada no meio, várias ferramentas sem nenhum G43 | Aviso |
| `GC002` | Saiu G-code, e ele não foi validado em máquina | Aviso |

Os erros seguram só o G-code, nunca as outras saídas.

O `GC001` sai uma vez por texto diferente em cada exportação. O texto não diz a linha nem as chapas, porque é a
chave do "ciente": se dissesse, mudar o projeto pediria a mesma ciência de novo. As chapas, com a primeira linha
em cada uma, vêm à parte (`SaidaGcode::onde_dos_avisos`).

## O arquivo `.axmaq`

JSON em UTF-8, até 1 MB, só com dados: nada nele é executado. Campo desconhecido é recusado. Um arquivo com
muitos problemas mostra os 20 primeiros e "e mais N"; o motivo de um JSON ruim vai até 300 caracteres.
Altura segura (`maquina.mesa.altura_segura`): mais que 0 e até 500 mm; em arquivo que se importa ou se salva (`.axmaq`, `.axperfil`), no mínimo 2 mm.

| Campo | Obrigatório | Exemplo | O que é |
|---|---|---|---|
| `tipo` | sim | `"axiordos_maquina"` | Sempre este texto |
| `versao` | sim | `1` | Versão do arquivo. Maior que a do programa: recusado, com o pedido de atualizar |
| `nome` | sim | `"Router da oficina"` | Até 80 caracteres |
| `fabricante`, `modelo`, `comando` | não | `"..."` | Até 80 caracteres cada um. `comando` é o controlador |
| `observacoes` | não | `"Vácuo por M10"` | Até 1000 caracteres, com quebra de linha |
| `maquina` | sim | `{ "mesa": ..., "ferramentas": ..., "corte": ..., "gcode": ... }` | O mesmo cadastro do perfil. Aqui `corte` e `gcode` são obrigatórios. `"de_exemplo": true` marca a máquina inventada: o arquivo é aceito, e o G-code dela não sai (`PF005`) |
| `exemplo_de_saida` | não | `["G21", ...]` | O G-code da peça de prova, linha a linha. Comentário e linha vazia não contam |

### `maquina.gcode`

| Campo | Exemplo | O que é |
|---|---|---|
| `extensao` | `"nc"` | Extensão do arquivo: 1 a 8 letras minúsculas ou dígitos |
| `fim_de_linha` | `"crlf"` | `crlf` ou `lf` |
| `casas_decimais` | `3` | 2 ou 3 |
| `arcos` | `"centro_relativo"` | `centro_relativo` (G2 e G3, com I e J a partir do ponto inicial) ou `so_retas` |
| `comentarios` | `"parenteses"` | `parenteses`, `ponto_e_virgula` ou `nenhum` |
| `altura_de_troca` | `50.0` | Obrigatório. Altura das viagens longas, em mm acima do topo da chapa: da `altura_segura` da mesa até 500 |
| `troca_so_com_t` | `true` | A palavra T troca a ferramenta sozinha, sem M6. Ausente = falso |
| `inicio` | `["G21", "G17", "G90", "G94", "G40", "G49", "G80", "M5"]` | Linhas do começo. A primeira pode ser `%` |
| `troca` | `["M6 T{t}", "G43 H{t}", "S{rpm} M3"]` | Linhas de cada troca. Precisa de `{t}` e `{rpm}` |
| `fim_da_ferramenta` | `["M5"]` | Linhas antes de trocar e antes do fim |
| `fim` | `["G0 X0 Y0", "M30"]` | Linhas do fim. A última pode ser `%`, depois do M30 |
| `rapido_z` | `"G0 Z{z}"` | Movimento rápido em Z |
| `rapido_xy` | `"G0 X{x} Y{y}"` | Movimento rápido em X e Y |
| `corte` | `"G1 X{x} Y{y} Z{z} F{f}"` | Corte reto |
| `arco_horario`, `arco_anti_horario` | `"G2 X{x} Y{y} Z{z} I{i} J{j} F{f}"` | Arcos |

As quatro listas (`inicio`, `troca`, `fim_da_ferramenta` e `fim`) têm até 100 linhas cada uma, e cada linha, até
120 caracteres.

Cada variável vem colada na letra dela (`X{x}`, nunca `X {x}` nem `X{x}{y}`): `{t}` depois de T ou H,
`{rpm}` depois de S, `{z_seguro}` e `{z_de_troca}` depois de Z. `{z_seguro}` e `{z_de_troca}` (a altura
segura e a de troca, já no zero do Z da máquina) e `{espessura}` (que pode ir em qualquer lugar) valem em
`inicio`, `troca`, `fim_da_ferramenta` e `fim`.

### Altura de troca

Entre dois cortes da mesma ferramenta, a viagem é na altura segura da mesa. As viagens longas são na altura
de troca, para passar por cima de batente, pinça e magazine:

- depois de `troca`: Z na altura de troca, X e Y do primeiro ponto, e só então Z na altura segura;
- antes de `fim_da_ferramenta`, em toda troca e no fim: Z na altura de troca. A troca e o estacionamento
  acontecem no alto.

O programa não conhece o curso do Z da máquina. Se a altura de troca (50 mm no genérico) não cabe nele, a
máquina para com alarme de fim de curso: baixe o campo.

### O que o conferidor exige fora do corte

- **Comprimento.** Se o programa tem G43 em alguma linha, todo Z, todo rápido em X e Y e todo corte pedem o H
  da ferramenta que está no fuso. O H não passa de uma troca para outra, e o G49 o desliga: depois dele, só
  `G0 G53 Z0`, `M5`, `M30` e o que não move a ferramenta. Com o Z recolhido assim, pode andar em X e Y.
- **Altura.** Na troca, até o primeiro corte e depois do último de cada ferramenta, a ferramenta está na
  altura de troca ou acima, ou recolhida (`G0 G53 Z0`). Ela só desce à altura segura no ponto em que vai
  cortar, nunca com o X e o Y desconhecidos.
- **Fuso.** M2 ou M30 com o fuso ligado é erro.

A recusa diz a linha e, nos ajustes mais comuns, o que mudar no modelo:

| No modelo | A saída |
|---|---|
| `T{t}` sem M6 | Pôr o M6 ou, se nesta máquina a T troca sozinha, ligar `troca_so_com_t` |
| `T{t}` e depois `M6`, com `troca_so_com_t` ligado | Se é o M6 que troca nesta máquina, desligar `troca_so_com_t`. Só tirar o M6 se a T troca mesmo sozinha |
| Um M que o conferidor não conhece (o do vácuo) logo antes de estacionar ou do M30 | Pôr `G0 Z{z_de_troca}` logo depois dele, ou `G0 G53 Z0` se o Z0 da máquina é o alto do eixo |
| `G91 G28 Z0` para recolher o Z | Usar `G0 G53 Z0`, se o comando o aceita e o Z0 da máquina é o alto do eixo |

### O autoteste

Ao importar, o programa valida o cadastro, gera uma peça de prova e a passa pelo conferidor. A peça é fixa:
numa chapa de 400 x 300 x 18 mm, um furo com a primeira broca e um retângulo com a primeira fresa de
contorno, com entrada em rampa e cantos em arco nos dois sentidos, até 5 mm de fundo. A mesa tem de caber a
chapa, e a máquina tem de ter broca ou fresa de contorno. Os avisos do conferidor voltam junto com o arquivo
lido, para a tela mostrar. Com `exemplo_de_saida`, o texto gerado tem de ser igual, linha a linha, fora os
comentários e as linhas vazias. Assim o arquivo prova que o programa ainda gera o que gerava quando alguém testou a
máquina. Quem grava o exemplo deve gravá-lo **depois** do teste na máquina: antes disso ele não prova nada.

## O que ajustar antes do primeiro teste

- **Número das ferramentas.** `posicao` é o T do programa. No cabeçote de brocas, cada broca costuma ter um T
  próprio, dado pelo comando. O cabeçote múltiplo ainda não é usado: cada furo sai sozinho.
- **G43 e a tabela H.** O genérico usa `G43 H{t}`. A tabela de comprimentos do comando tem de estar
  preenchida para cada ferramenta: com o H vazio ou velho, a ponta vai à altura errada, para baixo ou para
  cima. Onde o G43 não é conhecido, a máquina costuma parar com alarme, mas isso depende do comando: alguns
  podem ignorá-lo. Numa máquina sem troca automática, com o Z zerado na própria ferramenta, tire a linha do
  G43. Com troca automática, só a tire depois de saber como a máquina acerta o comprimento sozinha.
- **Espera do fuso.** O genérico não espera o fuso pegar rotação. Ponha um `G4` no fim de `troca`, com a
  unidade do comando (em uns o P é em segundos, em outros em milésimos).
- **Vácuo.** Ligue em `inicio` e desligue em `fim`, com o código M da máquina. O conferidor não conhece esses
  códigos: avisa (`GC001`) e considera perdida a posição. No `fim`, ponha `G0 Z{z_de_troca}` depois deles.
  M7, M8 e M9 também saem com aviso: na router, podem ser aspirador, sopro ou o recuo de uma broca.
- **Altura de troca.** Confira se 50 mm acima da chapa cabem no curso do Z e passam por cima do que houver na
  mesa. Mude `altura_de_troca` se não.
- **Recolher o Z.** Se o comando aceita, `G0 G53 Z0` antes da troca e do fim leva o Z ao alto da máquina.
  Confirme que Z0 da máquina é em cima.
- **Estacionamento.** O genérico acaba em `G0 X0 Y0`, o canto do zero, na altura de troca. Troque pelo ponto em
  que a chapa sai livre.
- **Zero.** Confira na mesa o canto do zero, o eixo do comprimento e se o Z zera no topo da chapa ou na mesa
  de sacrifício. O cabeçalho do programa diz o que ele supõe.
- **Origem (G54 a G59).** O genérico não escolhe nenhuma: vale a que estiver ativa na máquina quando o
  programa começa. Confira qual é antes de rodar, ou ponha a certa em `inicio`. Dita só depois do primeiro
  movimento, ela sai com aviso: o que veio antes foi feito na origem que estava ativa.

## Roteiro de teste seguro

1. Abra o programa no simulador do comando, se houver, e veja o desenho e os limites.
2. Confira na tabela do comando o comprimento (H) de cada ferramenta do cabeçalho, se o programa usa G43.
3. Sem chapa e com o zero do Z erguido mais que a espessura e a altura segura somadas (50 mm, por exemplo),
   rode bloco a bloco, com o avanço reduzido e a mão na parada de emergência. Confira o T de cada troca, o
   sentido de X e Y, o canto do zero e a descida do Z.
4. Com o zero no lugar, faça só um furo raso em material de sacrifício. Meça a posição e o fundo.
5. Corte uma peça pequena. Meça os lados, o diâmetro dos furos e o fundo do rasgo.
6. Só então grave o `exemplo_de_saida` no `.axmaq`, com a data e quem testou em `observacoes`.

## Limitações

- Um arquivo por chapa, com todas as ferramentas. Sem um arquivo por ferramenta para troca manual (`PF004`).
- Só a face de cima: sem verso, furo de borda, cabeçote múltiplo nem agregado.
- Só G-code com X, Y, Z absolutos, em milímetros, e arco com I e J relativos.
- O conferidor não sabe da altura real da ferramenta, de grampo, de ventosa nem do tempo de troca.
- Com 2 casas decimais, cada coordenada pode sair até 0,005 mm do desenho.
