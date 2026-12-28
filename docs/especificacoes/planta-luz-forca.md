# Planta de luz e força

## O que é

Uma planta para guiar a obra. O arquiteto marca na planta os pontos de luz, força, dados, TV e hidráulica e informa, se quiser, a potência, o circuito e qual interruptor acende qual luz.

**Não é projeto elétrico e não dimensiona nada.** O programa não escolhe bitola, disjuntor nem diâmetro de tubo, não divide circuitos e não soma potência. As folhas de luz e de força vão levar a frase (ainda não sai, ver "Ainda não feito"): "Planta orientativa de pontos. Não substitui o projeto elétrico."

Este texto descreve os dados do formato 30, isto é, o que o arquivo guarda. O que falta está em "Ainda não feito". Fonte: plano de planta de luz e força, decisões D1 a D9.

## Quadro de distribuição

Tipo `quadro`, sigla QD. É um ponto como os outros: pode ficar em parede (o normal) ou no piso.

```json
{"tipo": "quadro", "observacao": "QD1", "altura": 1500.0}
```

- Símbolo: um retângulo com a metade preenchida, na camada `AX-PONTOS`.
- Rótulo: a `observacao` sem espaços nas pontas, só a primeira linha, cortada em 12 caracteres. "QD1" com altura 1500 sai "QD1 h=150cm". Sem observação, sai "QD".

## Potência, comandos e circuito

`potencia_w` é o número inteiro de watts; a folha vai mostrar "100 W". `comandos` é a lista de letras: o interruptor tem as letras das teclas dele, e a luz tem a letra do interruptor que a acende. Dois interruptores com a mesma letra comandam a mesma luz (paralelo). Quando não há, não se grava.

```json
{"tipo": "luz_de_teto", "comandos": ["a"], "potencia_w": 100}
```

O programa não soma nem confere a potência.

## Eletrodutos

Tabela `eletrodutos` do projeto. Cada item liga dois pontos na planta:

```json
{"a": "<id do ponto>", "b": "<id do ponto>", "percurso": "teto", "flecha": 300.0, "estado": "sugerido"}
```

- `percurso`: `teto`, `piso` ou `parede`. Teto e parede têm linha contínua; piso, tracejada (o desenho ainda não foi feito).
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

## Ainda não feito

Cada item tem a etapa do plano.

- Validação das regras novas: faixa de potência, formato das letras, eletroduto com ponto inexistente ou par repetido (E1b).
- Desenho do eletroduto e dos textos de potência, circuito e letras (E2a). Legenda das folhas novas, com a quantidade e a frase fixa (E2b); hoje elas usam a legenda simples da folha "Pontos".
- As folhas Luz, Força, Dados e TV e Hidráulica no caderno. Hoje ele ainda sai com a folha "Pontos" (E3).
- Sugestão automática de eletrodutos e avisos da elétrica (E4).
- Telas: potência e letras no painel do ponto, ligar e editar eletroduto, sugerir e esquecer apagados (E5 e E6). Marcar, arrastar e editar o ponto na aba Planta já existem.
- iPad e ficha do celular abrem e gravam o arquivo novo sem perder nada, mas não marcam quadro, potência, letras nem eletroduto.
