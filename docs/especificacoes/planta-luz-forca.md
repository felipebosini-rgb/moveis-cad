# Planta de luz e força

## O que é

Uma planta para guiar a obra. O arquiteto marca na planta os pontos de luz, força, dados, TV e hidráulica e informa, se quiser, a potência, o circuito e qual interruptor acende qual luz.

**Não é projeto elétrico e não dimensiona nada.** O programa não escolhe bitola, disjuntor nem diâmetro de tubo, não divide circuitos e não soma potência. As folhas de luz, de força e de dados e TV levam a frase "Planta orientativa de pontos. Não substitui o projeto elétrico."; a de hidráulica não leva.

Este texto descreve os dados do formato 30, isto é, o que o arquivo guarda. O que falta está em "Ainda não feito". Fonte: plano de planta de luz e força, decisões D1 a D9.

## Quadro de distribuição

Tipo `quadro`, sigla QD. É um ponto como os outros: pode ficar em parede (o normal) ou no piso.

```json
{"tipo": "quadro", "observacao": "QD1", "altura": 1500.0}
```

- Símbolo: um retângulo com a metade preenchida, na camada `AX-PONTOS`.
- Rótulo: a `observacao` sem espaços nas pontas, só a primeira linha, cortada em 12 caracteres. "QD1" com altura 1500 sai "QD1 h=150cm". Sem observação, sai "QD".

## Potência, comandos e circuito

`potencia_w` é o número inteiro de watts; a folha mostra "100 W" nos tipos que levam potência (TB, TM, TA, TUE, LT, LP, AR e AC). `comandos` é a lista de letras: o interruptor tem as letras das teclas dele, e a luz tem a letra do interruptor que a acende. Dois interruptores com a mesma letra comandam a mesma luz (paralelo). Quando não há, não se grava.

```json
{"tipo": "luz_de_teto", "comandos": ["a"], "potencia_w": 100}
```

O programa não soma nem confere a potência.

## Eletrodutos

Tabela `eletrodutos` do projeto. Cada item liga dois pontos na planta:

```json
{"a": "<id do ponto>", "b": "<id do ponto>", "percurso": "teto", "flecha": 300.0, "estado": "sugerido"}
```

- `percurso`: `teto`, `piso` ou `parede`. Teto e parede têm linha contínua; piso, tracejada.
- `flecha`: milímetros, com sinal. É quanto o meio da curva se afasta da reta de `a` a `b`. Zero é reta. Positiva é à esquerda de quem vai de `a` para `b`.
- `estado`:
  - `sugerido`: criado pelo programa. Quando o arquiteto muda, passa a manual.
  - `manual`: feito pelo arquiteto. A sugestão não mexe nele.
  - `recusado`: apagado pelo arquiteto. Fica guardado, não é desenhado, e a sugestão nunca mais propõe esse par.

O eletroduto diz quem se liga a quem, na planta. Não é o circuito (um tubo pode levar vários) e não duplica o `cano` do ponto, que diz por onde o tubo passa dentro da parede, com medida.

## Famílias e folhas

Cada ponto pertence a uma família. Um eletroduto liga pontos da mesma família; o quadro serve a todas.

| Família | Tipos (sigla) |
|---|---|
| Luz | luz de teto (LT), luz de parede (LP), arandela (AR), interruptor (S), interruptor paralelo (S3) |
| Força | tomada baixa (TB), média (TM), alta (TA), uso específico (TUE), ar-condicionado (AC) |
| Dados e TV | dados (DD), TV (TV) |
| Hidráulica | água fria (AF), água quente (AQ), esgoto (ESG), ralo (RL), gás (GAS), registro de água (RA), registro de gás (RG) |

O conteúdo de cada planta do caderno (`conteudo` da vista `planta_do_caderno`) mostra:

| Conteúdo (JSON) | Mostra | Quadro |
|---|---|---|
| `luz` | família de luz | sim |
| `forca` | família de força; dados e TV, se a opção estiver desligada | sim |
| `dados_e_tv` | família de dados e TV | sim |
| `hidraulica` | família de hidráulica | não |

A opção `meta.dados_e_tv_em_folha_propria` (padrão `false`, não gravada quando é `false`) decide onde ficam dados e TV. Desligada, saem na folha de força. Ligada, têm folha própria, depois da força.

No caderno, cada nível tem uma folha por conteúdo que tem ponto nele, nesta ordem: "Luz", "Força", "Dados e TV" (só com a opção ligada) e "Hidráulica", com o sufixo do nível (por exemplo, "Luz - Térreo"). Essas folhas substituem a antiga "Pontos". O quadro (QD) não faz sair uma folha. Ele é desenhado em cada folha de luz, força e dados e TV do nível (as que levam quadro); só a pendência de altura dele cita a primeira delas, e, sem nenhuma, a planta do nível. A caixa da vista dessas folhas mede os textos alinhados à esquerda a partir do ponto de inserção. Entre os arcos, só o do eletroduto (`AX-ELETRODUTO`) é medido pelo trecho varrido; os outros são medidos como o círculo inteiro.

Ao regenerar o caderno (D8), a "Pontos" automática de uma versão antiga some. A editada, ou com o carimbo mexido à mão, fica junto das novas até o arquiteto apagá-la.

## Sugestão, comandos e avisos (E4)

A sessão tem os comandos abaixo; os botões e a lista na tela estão em "Faixa dos eletrodutos e avisos", mais adiante neste documento. Cada comando que muda o projeto é um passo só de desfazer. Comando sem mudança não cria passo e não altera a barra, com duas exceções: "Nada a esquecer." (esquecer sem apagados) e a contagem de sugerir, que sempre sai.

- **Do nível e da família:** o eletroduto tem uma ponta no nível, e cada ponta que não é quadro é da família. Quadro com quadro vale para todas as famílias.
- **Sugerir** (`sugerir_eletrodutos`, nível e família): propõe os eletrodutos de Luz ou de Força do nível, pelas regras D10 a D14 do plano. Um `sugerido` atual igual ao novo (mesmo par, mesmo sentido, flecha e percurso) fica com o mesmo identificador; os outros saem; os que faltam entram. `manual` e `recusado` não mudam. A mensagem sai como "12 sugeridos, 3 seus mantidos, 1 apagado respeitado.", com singular e plural. Dados e TV não têm sugestão: "Dados e TV não têm sugestão: ligue os pontos à mão." Hidráulica não tem sugestão: "Hidráulica não tem eletroduto."
- **Esquecer apagados** (`esquecer_eletrodutos_apagados`, nível e família): tira de vez os `recusado` do nível e da família.
- **Ligar** (`ligar_pontos`): cria um `manual`, `teto`, com a flecha padrão. Um par apagado vira `manual` no mesmo registro, com sentido, flecha e percurso novos. Recusa com mensagem: pontos iguais, já ligados, tipos que não se ligam, níveis diferentes, ou pontos no mesmo lugar. Os tipos se ligam pelo critério de `podem_ser_ligados`: mesma família, ou um quadro; hidráulico nunca. Dados e TV se ligam entre si e com o quadro. A mensagem usa o nome do tipo, por exemplo "Tomada baixa e Dados não se ligam por eletroduto.".
- **Mudar flecha e mudar percurso:** viram `manual`. Valor igual não muda nada.
- **Apagar:** vira `recusado`. Eletroduto apagado não se edita: "Esse eletroduto não existe mais."
- **Somente leitura** recusa todos esses comandos.

### Avisos da elétrica

`avisos_da_eletrica(projeto, nível)` é uma função pura: uma lista própria, ao lado do botão Sugerir. O nível é opcional; sem nível (`None`), vale para os pontos que não têm nível. **Não entra em "A definir" e nunca impede o PDF.** Ponto a demolir não conta. Cada aviso sai por item, na ordem abaixo e por identificador.

- **Nível sem quadro:** há ponto de Luz, Força ou Dados e nenhum quadro.
- **Interruptor sem luz ligada:** sem letra, ou "Interruptor sem luz ligada (tecla x)", um por letra que nenhuma luz do nível tem. A luz conta só pela primeira letra, a que o desenho mostra.
- **Luz sem interruptor:** sem letra, ou com a primeira letra que nenhum interruptor do nível tem.
- **Ponto sem eletroduto** (regra 4): a família do ponto tem eletroduto no nível quando há algum eletroduto do nível, recusado incluído, com uma ponta que não é quadro e é da família. Quadro com quadro não conta para família nenhuma. Quadro não recebe este aviso. Interruptor sem letra não recebe este aviso: já recebe o dele.
- **Ligado** (regra 5): o ponto está ligado se há eletroduto não recusado no próprio ponto, ou em ponto da mesma família na mesma posição. Ponto na mesma posição de um quadro conta como ligado. Tomada na vertical de um interruptor ligado continua avisando.
- **Luz** (regra 6): um eletroduto interruptor–luz só conta para a luz se o interruptor tem outro eletroduto não recusado, e só quando o nível tem quadro. Quadro–S–luz é ligação real; quadro–luz apagado com só S–luz deixa a luz solta e avisa. Sem quadro no nível, S–luz conta para a luz. Para o interruptor, o eletroduto conta sempre.
- **Dados** (regra 7): sugerir em Força também retira os sugeridos de Dados do nível, que ficaram de uma tomada trocada para dados. Manual e recusado de Dados ficam intactos.
- **Eletroduto que não aparece** (regra 8): não recusado, e um destes: a ligação não é permitida pelo `podem_ser_ligados`; uma ponta sem posição em planta; níveis diferentes; ou pontos a menos de 1 mm.

Limitação: duas luzes ligadas entre si e isoladas do quadro não geram aviso.

## Regras que o programa confere

- Potência: de 1 a 100000 W. Fora disso, não grava.
- Letras de comando: até 3 por ponto; cada uma de 1 ou 2 letras minúsculas, de a a z; nenhuma repetida.
- Eletroduto: liga dois pontos que existem e não são o mesmo; a flecha é um número finito de -100000 a 100000 mm; o par de pontos não se repete, em nenhuma ordem nem em nenhum estado.
- Não recusa: flecha maior que metade da distância, pontos de níveis ou famílias diferentes, pontos sobrepostos.
- Cômodo do ponto de parede: o programa procura o cômodo a 21 mm da face, para dentro do cômodo. Um ponto de parede a menos de 20 mm de outra parede pode ficar sem cômodo nenhum; isso não é erro.
- Eletroduto liga pontos da mesma família, ou qualquer ponto com o quadro; nunca com hidráulico. Ao trocar o tipo de um ponto, sai o eletroduto que o tipo novo não pode ligar. Apagar um ponto apaga os eletrodutos dele, num passo só; desfazer devolve tudo.

## Desenho na planta

Só as plantas de luz, força e dados e TV desenham eletroduto e os textos extras (`ConteudoDaPlanta::mostra_eletrodutos`). A planta de pontos, a sem móveis e a de demolir e construir saem como antes.

**Eletroduto.** Desenha quando o estado não é `recusado`, os dois pontos saem nesta planta (a parede deles foi desenhada, ou o cômodo do piso ou do forro é do nível), o tipo de cada ponto pode ligar ao outro e a distância em planta é de 1 mm ou mais. Senão, sai em silêncio (o aviso é do E4). A flecha vale no máximo metade da distância; abaixo de 0,5 mm é reta; senão é um arco que passa pelo meio afastado. Teto e parede: linha contínua na camada `AX-ELETRODUTO`. Piso: a mesma camada, tracejada.

**Textos do ponto.** Depois do texto de hoje, separados por espaço, sai o que existir, nesta ordem:
1. letras: interruptor (S e S3) com todas, separadas por vírgula; luz (LT, LP e AR), só a primeira; outros tipos, nenhuma;
2. potência em `N W`, só em TB, TM, TA, TUE, LT, LP, AR e AC;
3. circuito, sem espaços nas pontas.

Exemplos: `LT A DEFINIR a 100 W C1`, `S h=110cm a,b`, `TB h=30cm 600 W C3`. Numa linha só, o rótulo inteiro segue a regra de hoje: vermelho com `A DEFINIR`. Quando o rótulo sai em duas linhas (texto de hoje e extras), o texto de hoje fica vermelho se a altura é `A DEFINIR`, e os extras não ficam vermelhos.

**Legenda.** Luz, força, dados e TV e hidráulica levam a legenda de instalações: um item por tipo que aparece, na ordem do enum, com o símbolo de verdade e a quantidade de pontos que a planta desenha (`TB - Tomada baixa (3)`). O ponto de parede de outro ambiente, ou de parede sem corpo, não conta: a legenda diz o que a planta mostra. Depois, só se o eletroduto foi desenhado daquele percurso: `Eletroduto no teto ou na parede` (linha contínua) e `Eletroduto no piso` (tracejada). Por fim, só em luz, força e dados e TV, a frase em duas linhas de texto, no mesmo passo de 8 mm: `Planta orientativa de pontos.` e `Não substitui o projeto elétrico.` A hidráulica não leva a frase. Sem ponto desenhado, a legenda e a frase não saem. Pontos e demolir e construir continuam com a legenda simples de antes.

**Ids.** Os símbolos e os textos da legenda têm Id derivado do nível e do item, nunca o de um ponto: clicar na legenda não seleciona ponto.

## Eletroduto na planta (E6a e E6b)

**Clicar e selecionar.** Clique no arco do eletroduto e ele fica selecionado. Se o clique cai na ponta do arco, sobre o símbolo de um ponto, o ponto ganha. A ordem é: abertura, depois ponto, pilar, móvel, escada e decoração; depois o eletroduto; depois parede e viga.

**Apagar.** Com o eletroduto selecionado, aperte Del (ou o comando E). Ele não some do arquivo: fica apagado, e a sugestão não o traz de volta. Desfazer devolve. Se o ponto e o eletroduto dele são apagados juntos, sai tudo num passo só.

**Mudar a curva (arrastar o meio).** Com um só eletroduto selecionado, aperte no meio do arco e arraste. A curva segue o cursor:
- a flecha é a distância, em milímetros, da reta até o cursor, medida na perpendicular. É positiva do lado esquerdo de quem vai do primeiro ponto ao segundo, e negativa do lado direito;
- ela para na metade da distância entre os dois pontos: arrastar mais longe não aumenta a curva;
- ao soltar, a curva vira do arquiteto (estado "Manual"), e sugerir de novo não a muda;
- Esc cancela o arrasto, e soltar no mesmo lugar não cria passo de desfazer;
- o arrasto não usa SALTO, ORTO nem captura: vale o cursor exato. Ele só começa se o aperto cai na área do meio (a mira mais 4 px), e a diferença entre o aperto e o meio é descontada, então a curva não pula;
- se o eletroduto ou um dos pontos mudar no meio do arrasto, ou se a vista trocar, nada é gravado e aparece "Esse eletroduto não existe mais.".

**Mover, esticar e copiar.** O eletroduto acompanha os pontos: M, S e copiar não o movem sozinho. Se só o eletroduto está selecionado, o comando recusa com "O eletroduto acompanha os pontos. Para mudar a curva, arraste o meio dele.". Se o ponto e o eletroduto estão juntos, só o ponto anda.

**Ligar (LIGAR, `LIG`).** Dois cliques em pontos de instalação criam um eletroduto entre eles, com a curva padrão e o estado "Manual". Depois do segundo, pede o próximo par até Enter ou Esc. Regras principais:
- começa só com a planta gerada na tela, em Luz, Força ou Dados e TV;
- o clique é cru (sem SALTO, ORTO nem captura) e pega o ponto pela linha ou pelo meio do símbolo; os pontos que a tela não mostra não contam;
- o segundo clique usa a mesma conta de `ligar_pontos`; a mensagem de erro é a dela, e nada é gravado;
- a seleção não muda durante o comando;
- Ctrl+Z com o primeiro ponto escolhido solta esse ponto; sem ele, desfaz o último eletroduto criado neste comando;
- se o primeiro ponto some, ou o seletor ou a vista mudam, o comando solta o ponto com a mensagem do caso e não grava nada.

## Ainda não feito

Cada item tem a etapa do plano.

- iPad e ficha do celular abrem e gravam o arquivo novo sem perder nada, mas não marcam quadro, potência, letras nem eletroduto.

## Instalações na planta (núcleo, E5a)

A aba Planta mostra só um grupo de pontos por vez: **Só símbolos** (o padrão), **Luz**, **Força**, **Dados e TV** e **Hidráulica**. A escolha é estado da tela: não é gravada no projeto.

- "Dados e TV" só é oferecida com a opção do caderno **Dados e TV em folha própria** ligada. Com ela desligada, uma escolha antiga de Dados e TV vale como Força.
- Trocar a opção troca a vista gerada; trocar pela mesma opção não refaz nada. Os pontos que o grupo novo não mostra saem da seleção; o resto fica selecionado.
- Criar um ponto que a opção em vigor não mostra avisa: "Não aparece em Luz: volte a "Só símbolos" para ver.", e o ponto criado não fica selecionado.
- O painel do ponto tem **potência** (só em tomadas, luzes e ar-condicionado; inteiro de 1 a 100000 W) e **letras de comando** (uma na luz, até três no interruptor, de a a z, uma ou duas letras cada, sem repetir). Tipo que não tem o campo ignora o valor do painel. Trocar o tipo segue as regras de `trocar_tipo_do_ponto`: hidráulico perde a potência, e a luz e o interruptor cortam as letras no limite do tipo novo.
- Potência e letras entram no mesmo passo de desfazer ("Editar ponto").

A tela está em "Tela da aba Planta (E5c)", e o comando que liga luzes às teclas em "Comanda (E5b)".

## Comanda (E5b): ligar luzes às teclas

Comando `COMANDA` (ou `CMD`). Liga as luzes às teclas de um interruptor, pela planta.

Como começa:
- A planta precisa estar gerada na tela (não no desenho livre) e a instalação "Luz" escolhida.
- Selecione um interruptor (ou interruptor paralelo) e digite `COMANDA`. Com outra coisa selecionada, ou com mais de um item, o comando não começa e diz o que fazer.
- Um interruptor tem até 3 teclas. Cada tecla é uma letra (a, b, c...).

Como funciona:
- Uma letra vale dentro do nível. A letra nova é a primeira que nenhum ponto do nível usa (interruptor, luz ou a demolir): a, b, ..., z, depois aa, ab, ...
- Clique numa luz (teto, parede ou arandela). A luz recebe a tecla atual.
- Vale clicar na linha ou no meio do símbolo da luz.
- Se a luz não tem letra, ela recebe a tecla atual. Se a tecla é nova (`N`), a primeira letra livre vai para o interruptor e para a luz.
- Com uma tecla existente escolhida, luz de outra tecla é recusada e nada muda. Com tecla nova, o interruptor adota a letra que a luz já tem (é o paralelo: dois interruptores na mesma luz).
- Se a luz já é da tecla atual, ela perde a letra. Se era a última luz da tecla, o interruptor também perde a tecla.
- Opção `Tecla`: digite a letra da tecla que o interruptor tem, `N` ou `NOVA` para tecla nova, ou deixe em branco para manter a tecla atual. Letra que o interruptor não tem é recusada.
- Luz a demolir não recebe tecla.
- Cada clique que muda algo é um passo de desfazer. O comando continua até Enter ou Esc. A seleção fica no interruptor.

## Tela da aba Planta (E5c)

### Seletor "Instalações" (aba Planta)

- Na barra de cima da planta, entre o seletor de vista e o de desenhos, aparece o seletor "Instalações: ".
- Opções: "Só símbolos", "Luz", "Força", "Hidráulica" e, com a folha própria de dados e TV ligada no projeto, "Dados e TV".
- Só aparece na vista Planta. Não aparece no corte, na elevação, no desenho livre nem na aba Prancha.
- Escolher uma opção muda só o que a planta mostra. Não muda o projeto e não cria passo de desfazer.
- Índice fora da lista não muda nada.

### Painel "Propriedades do ponto"

- Depois de "Altura", aparece "Potência (W)" para os tipos que têm potência (tomadas, luzes e ar-condicionado). A linha segue o tipo escolhido na caixa e muda na hora.
- Aparece "Letra" (luz) ou "Teclas (letras)" (interruptor), para os tipos com letras. O exemplo do campo é "a" ou "a, b".
- Interruptor já gravado mostra o botão "Comanda...", ao lado de "Aplicar". O botão fecha o painel e começa a Comanda. Se a planta não está em Luz, ela muda para Luz antes. Se a Comanda não começa (por exemplo, em somente leitura), o motivo sai na linha de comando. Com mudança não aplicada, a Comanda não começa: o painel fica aberto com o aviso "Há mudança não aplicada. Use Aplicar para gravá-la." O botão leva à aba Planta quando a planta não está visível. Se a Comanda é recusada, o seletor de instalações volta ao que era.
- Potência: vazio é sem potência; "100", "100 W" e "100w" são aceitos; o intervalo é de 1 a 100 000 W. O texto que não é número dá aviso e não grava.
- Letras: separadas por vírgula, ponto e vírgula ou espaço, em minúsculas. A luz leva uma letra; o interruptor, até três.
- Campo sem toque, e linha escondida, mantêm o valor gravado. As letras gravadas voltam sem toque mesmo que passem do limite do tipo novo; o editor corta ao gravar (um interruptor com "a, b, c" trocado para luz de parede vira "a", num passo só).
- O miolo do painel rola; "Aplicar" e "Comanda..." ficam fora dele, sempre visíveis.

### Faixa da Comanda

- Aparece no lugar da faixa do ponto, só com a Comanda ativa. As duas faixas nunca aparecem juntas.
- Tem a caixa "Tecla" e o texto de ajuda "Clique nas luzes. Esc termina.".
- Opções: "Tecla nova" (só quando o interruptor tem menos de três teclas), depois "Tecla x" para cada letra do interruptor.
- No começo, sem teclas, a caixa mostra "Tecla nova". Depois do primeiro clique numa luz, mostra a tecla que a luz recebeu (por exemplo, "Tecla a").
- Esc na caixa devolve o teclado à linha de comando, sem encerrar a Comanda.
- Com as teclas do interruptor já completas (três), a caixa não oferece "Tecla nova".
- O botão "Comanda" fica na faixa PLANTA 2D, como texto, sem ícone novo.

### Caderno de pranchas

- Abaixo da tabela de escalas há a caixa "Dados e TV em folha própria", com a dica "Desligada, dados e TV saem na folha de Força."
- A caixa vale para o projeto na hora: grava a opção no projeto e refaz a prévia. O texto do alto da tela diz: "A opção de dados e TV vale para o projeto na hora."
- Em somente leitura, a mensagem aparece na tela e a caixa volta ao valor do projeto.

### "A DEFINIR"

- Quando um ponto não aparece na planta e as instalações não estão em "Só símbolos", a mensagem diz: "O ponto não aparece em <opção em vigor>: volte o seletor Instalações para "Só símbolos" e clique de novo."
- Nos outros casos, a mensagem é a de sempre.

## Faixa dos eletrodutos e avisos (E6c e E6d)

A faixa embaixo da planta, em Luz, Força e Dados e TV, tem "Sugerir", "Ligar", "Esquecer apagados" e "Avisos (N)". "Ligar" começa o comando de dois cliques em pontos. Com eletrodutos selecionados, a faixa mostra a caixa "Percurso" (Teto, Piso, Parede; "Vários" quando misturados) e "Apagar". O título "Eletrodutos" aparece quando a faixa cabe na janela; na metade da tela, some.

"Avisos (N)" conta os avisos do nível em exibição, de todas as famílias. O diálogo "Avisos da elétrica" lista cada um, com o lugar em uma linha menor. Tocar numa linha com ponto ou eletroduto fecha o diálogo, troca a instalação da planta se ela não mostra o item, seleciona só esse item e o põe na vista. "Nível sem quadro" não tem item e não reage. Esc e "Fechar" também fecham. A lista é a foto do momento em que abriu; com ela aberta, muda junto com o projeto.
