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
incompleto não parecer completo. A tela e a gravação em disco são de outra etapa.

| Código | O que é | Nível |
|---|---|---|
| `PF003` | Falta `maquina.gcode` no cadastro | Erro |
| `PF004` | Máquina sem troca automática e chapa com mais de uma ferramenta | Erro |
| `FB023` | Um movimento passa do curso da mesa, no fim ou no meio de um arco | Erro |
| `IN002` | Erro interno do gerador | Erro |
| `IN003` | O conferidor recusou o programa: modelo de linha errado ou defeito do programa | Erro |
| `GC001` | Algo que o conferidor não sabe julgar, como um código M que ele não conhece | Aviso |
| `GC002` | Saiu G-code, e ele não foi validado em máquina | Aviso |

Os erros seguram só o G-code, nunca as outras saídas.

## O arquivo `.axmaq`

JSON em UTF-8, até 1 MB, só com dados: nada nele é executado. Campo desconhecido é recusado.

| Campo | Obrigatório | Exemplo | O que é |
|---|---|---|---|
| `tipo` | sim | `"axiordos_maquina"` | Sempre este texto |
| `versao` | sim | `1` | Versão do arquivo. Maior que a do programa: recusado, com o pedido de atualizar |
| `nome` | sim | `"Router da oficina"` | Até 80 caracteres |
| `fabricante`, `modelo`, `comando` | não | `"..."` | Até 80 caracteres cada um. `comando` é o controlador |
| `observacoes` | não | `"Vácuo por M10"` | Até 1000 caracteres, com quebra de linha |
| `maquina` | sim | `{ "mesa": ..., "ferramentas": ..., "corte": ..., "gcode": ... }` | O mesmo cadastro do perfil. Aqui `corte` e `gcode` são obrigatórios |
| `exemplo_de_saida` | não | `["G21", ...]` | O G-code da peça de prova, linha a linha, comentários inclusive |

### `maquina.gcode`

| Campo | Exemplo | O que é |
|---|---|---|
| `extensao` | `"nc"` | Extensão do arquivo: 1 a 8 letras minúsculas ou dígitos |
| `fim_de_linha` | `"crlf"` | `crlf` ou `lf` |
| `casas_decimais` | `3` | 2 ou 3 |
| `arcos` | `"centro_relativo"` | `centro_relativo` (G2 e G3, com I e J a partir do ponto inicial) ou `so_retas` |
| `comentarios` | `"parenteses"` | `parenteses`, `ponto_e_virgula` ou `nenhum` |
| `troca_so_com_t` | `true` | A palavra T troca a ferramenta sozinha, sem M6. Ausente = falso |
| `inicio` | `["G21", "G17", "G90", "G40", "G49", "G80"]` | Linhas do começo. A primeira pode ser `%` |
| `troca` | `["M6 T{t}", "G43 H{t}", "S{rpm} M3"]` | Linhas de cada troca. Precisa de `{t}` e `{rpm}` |
| `fim_da_ferramenta` | `["M5"]` | Linhas antes de trocar e antes do fim |
| `fim` | `["G0 X0 Y0", "M30"]` | Linhas do fim. A última pode ser `%`, depois do M30 |
| `rapido_z` | `"G0 Z{z}"` | Movimento rápido em Z |
| `rapido_xy` | `"G0 X{x} Y{y}"` | Movimento rápido em X e Y |
| `corte` | `"G1 X{x} Y{y} Z{z} F{f}"` | Corte reto |
| `arco_horario`, `arco_anti_horario` | `"G2 X{x} Y{y} Z{z} I{i} J{j} F{f}"` | Arcos |

Cada variável vem colada na letra dela (`X{x}`, nunca `X {x}` nem `X{x}{y}`): `{t}` depois de T ou H,
`{rpm}` depois de S, `{z_seguro}` depois de Z. `{z_seguro}` (a altura segura, já no zero do Z da máquina) e
`{espessura}` (que pode ir em qualquer lugar) valem em `inicio`, `troca`, `fim_da_ferramenta` e `fim`.
Depois da troca o programa sempre diz o Z, na altura segura, antes de andar em X e Y.

### O autoteste

Ao importar, o programa valida o cadastro, gera uma peça de prova e a passa pelo conferidor. A peça é fixa:
numa chapa de 400 x 300 x 18 mm, um furo com a primeira broca e um retângulo com a primeira fresa de
contorno, com entrada em rampa e cantos em arco nos dois sentidos, até 5 mm de fundo. A mesa tem de caber a
chapa, e a máquina tem de ter broca ou fresa de contorno. Com `exemplo_de_saida`, o texto gerado tem de ser
igual, linha a linha. Assim o arquivo prova que o programa ainda gera o que gerava quando alguém testou a
máquina. Quem grava o exemplo deve gravá-lo **depois** do teste na máquina: antes disso ele não prova nada.

## O que ajustar antes do primeiro teste

- **Número das ferramentas.** `posicao` é o T do programa. No cabeçote de brocas, cada broca costuma ter um T
  próprio, dado pelo comando. O cabeçote múltiplo ainda não é usado: cada furo sai sozinho.
- **G43.** O genérico usa `G43 H{t}`. Se a máquina não o conhece, ela para com alarme: tire a linha só depois
  de saber como ela compensa o comprimento. Sem compensação, a ponta vai à altura errada.
- **Espera do fuso.** O genérico não espera o fuso pegar rotação. Ponha um `G4` no fim de `troca`, com a
  unidade do comando (em uns o P é em segundos, em outros em milésimos).
- **Vácuo.** Ligue em `inicio` e desligue em `fim`, com o código M da máquina. O conferidor não conhece esses
  códigos: avisa (`GC001`) e considera perdida a posição. No `fim`, ponha `G0 Z{z_seguro}` depois deles.
- **Recolher o Z.** Se o comando aceita, `G0 G53 Z0` antes da troca e do fim leva o Z ao alto da máquina.
  Confirme que Z0 da máquina é em cima.
- **Estacionamento.** O genérico acaba em `G0 X0 Y0`, o canto do zero, na altura segura. Troque pelo ponto em
  que a chapa sai livre.
- **Zero.** Confira na mesa o canto do zero, o eixo do comprimento e se o Z zera no topo da chapa ou na mesa
  de sacrifício. O cabeçalho do programa diz o que ele supõe.

## Roteiro de teste seguro

1. Abra o programa no simulador do comando, se houver, e veja o desenho e os limites.
2. Sem chapa e com o zero do Z erguido mais que a espessura e a altura segura somadas (50 mm, por exemplo),
   rode bloco a bloco, com o avanço reduzido e a mão na parada de emergência. Confira o T de cada troca, o
   sentido de X e Y, o canto do zero e a descida do Z.
3. Com o zero no lugar, faça só um furo raso em material de sacrifício. Meça a posição e o fundo.
4. Corte uma peça pequena. Meça os lados, o diâmetro dos furos e o fundo do rasgo.
5. Só então grave o `exemplo_de_saida` no `.axmaq`, com a data e quem testou em `observacoes`.

## Limitações

- Um arquivo por chapa, com todas as ferramentas. Sem um arquivo por ferramenta para troca manual (`PF004`).
- Só a face de cima: sem verso, furo de borda, cabeçote múltiplo nem agregado.
- Só G-code com X, Y, Z absolutos, em milímetros, e arco com I e J relativos.
- O conferidor não sabe da altura real da ferramenta, de grampo, de ventosa nem do tempo de troca.
- Com 2 casas decimais, cada coordenada pode sair até 0,005 mm do desenho.
