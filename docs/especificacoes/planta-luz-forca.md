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

## Ainda não feito

Cada item tem a etapa do plano.

- A opção de dados e TV em folha própria não tem tela: hoje muda só pelo arquivo.
- Sugestão automática de eletrodutos e avisos da elétrica (E4).
- Telas: potência e letras no painel do ponto, ligar e editar eletroduto, sugerir e esquecer apagados (E5 e E6). Marcar, arrastar e editar o ponto na aba Planta já existem.
- iPad e ficha do celular abrem e gravam o arquivo novo sem perder nada, mas não marcam quadro, potência, letras nem eletroduto.
