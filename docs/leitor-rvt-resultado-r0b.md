# Leitor de RVT, etapa R0b: paredes pela malha salva

> Atualização de 25/12/2026: com a `rvt` 0.31.0, a parede voltou a sair com o contorno calculado, e a malha salva só confere. Desenhar pela malha virou opção (`Paredes::PelaMalha`). Os números atuais estão em [leitor-rvt-resultado-v031.md](leitor-rvt-resultado-v031.md). O que segue é o registro da 0.29.0.

Status: medido em 23/12/2026, com a `rvt` 0.29.0. Plano aprovado pelo Felipe em 23/12/2026, 00:22 UTC. Continua a prova R0 ([leitor-rvt-resultado-r0.md](leitor-rvt-resultado-r0.md)), com as mesmas amostras, que não estão no repositório.

## 1. Veredito

- **As paredes certas foram de 74,2% para 94,8%** nos 7 projetos grandes (3.075 de 3.243), pela medida "mesmo espaço" com tolerância de 10 mm.
- **O critério ainda não foi atingido.** Ele pede 95% ou mais em pelo menos 3 projetos, e só 2 dos 7 grandes chegam lá. Os 4 pares de terreno dão 100%, mas têm 14, 14, 2 e 2 paredes e não servem para completar a conta.
- **O Revit 2024 segue reprovado**, também pelos motivos da R0 que esta etapa não tratou: cota dos pavimentos em zero, lajes e portas de habitação, eixo de parede nativa sem dado.
- 2023 e 2025 a 2027 usam a malha, mas **não foram medidos**: falta o IFC do Revit para comparar, e de 2025 a 2027 não há nem arquivo de projeto. De 2016 a 2022 nada mudou.
- O pacote continua fora do programa.

## 2. O que mudou e por quê

O Revit guarda duas informações sobre cada parede: a receita (eixo, espessura, encontro com as vizinhas) e o último desenho 3D que ele mesmo fez. A `rvt` refazia a conta a partir da receita e errava em parte dos cantos. Agora o `leitor_rvt` usa o desenho pronto, então não precisa adivinhar a regra do canto.

O desenho já vem com o furo das portas e janelas. Por isso o corte do vão sai do IFC nessas paredes, senão elas seriam cortadas duas vezes. O vínculo entre parede, vão e porta fica no relatório da leitura.

## 3. A medida "mesmo espaço"

A malha e o IFC do Revit repartem o canto de jeitos diferentes: num, a parede A vai até a ponta e a B encosta nela; no outro, é o contrário. O canto fica cheio nos dois casos, mas a caixa de cada parede muda. Comparar parede por parede acusa erro onde a construção é a mesma.

A medida nova pergunta: o espaço que esta parede ocupa está ocupado por parede também do outro lado? Só passa o que difere até 10 mm. Parede faltando, parede a mais e malha aberta contam como erro. A definição completa está no topo de `crates/leitor_rvt/src/mesmo_espaco.rs`.

**O comprimento de uma parede sozinha não é confiável.** Mesmo entre as certas, a caixa chega a diferir 605 mm. Por isso o relatório marca toda parede da malha como "comprimento a conferir": ela serve para ver e compor o ambiente, não para orçar nem cortar.

## 4. Resultado por projeto

"Antes" é o contorno calculado, na mesma medida.

| Projeto | Antes | Agora | Sobrepostas a outro elemento | Malha aberta na referência |
|---|---:|---:|---:|---:|
| Housing_Concrete_As-Built | 283/369 (76,7%) | 347/369 (94,0%) | 1 | 0 |
| Housing_Concrete_BuildingPermit | 280/345 (81,2%) | 322/345 (93,3%) | 1 | 0 |
| Housing_Timber_As-Built | 275/367 (74,9%) | 332/367 (90,5%) | 6 | 1 |
| Housing_Timber_BuildingPermit | 270/355 (76,1%) | 325/355 (91,5%) | 8 | 0 |
| Office_Concrete_As-Built | 496/607 (81,7%) | 593/607 (**97,7%**) | 1 | 3 |
| Office_Concrete_BuildingPermit | 427/589 (72,5%) | 580/589 (**98,5%**) | 0 | 4 |
| Office_Timber_As-Built | 375/611 (61,4%) | 576/611 (94,3%) | 3 | 2 |
| **Total dos 7** | **2.406/3.243 (74,2%)** | **3.075/3.243 (94,8%)** | **20** | **10** |
| Terrenos (4) | 28/32 | 32/32 | 0 | 0 |

As colunas da direita estão dentro das erradas, não somam às certas. Nenhuma parede sobra nem falta nos 11 pares.

O plano estimava 95,7%. A medida ficou mais rígida que a do protótipo: tolerância de 10 mm em vez de 15, cortes em todas as alturas e malha aberta recusada. Não separamos o peso de cada uma.

**Maior erro medido**, fora as de malha aberta, que não puderam ser medidas:

| Projeto | Maior trecho errado (mm) | Maior diferença de caixa (mm) |
|---|---:|---:|
| Housing_Concrete_As-Built | 1.400 | 420 |
| Housing_Concrete_BuildingPermit | 1.400 | 435 |
| Housing_Timber_As-Built | 1.400 | 395 |
| Housing_Timber_BuildingPermit | 1.400 | 371 |
| Office_Concrete_As-Built | 405 | 330 |
| Office_Concrete_BuildingPermit | 405 | 605 |
| Office_Timber_As-Built | 5.830 | 1.697 |

Nenhuma parede dos 11 pares tem até 10 mm de espessura. A regra própria para essas só foi provada com IFC gerado.

**Pares de paredes que se sobrepõem** (nosso arquivo / IFC do Revit), na ordem da tabela: 12/37, 6/27, 7/85, 8/80, 35/117, 13/89 e 41/282.

### O que piorou, nos 7 projetos grandes

- **Medida antiga, parede por parede:** as paredes dentro de 5 mm caíram de 2.381 para 2.176, e as fora sem aviso de aproximação subiram de 862 para 1.067, pelo motivo da seção 3. Ela continua na saída do `comparar`, só como informação.
- **Pavimento, laje, porta, janela e cômodo** casam como antes. As 47 lajes de patamar que estavam fora de 5 mm agora estão dentro.

## 5. As 168 paredes que não batem

Contagens aproximadas, feitas no protótipo (169 paredes) e agrupadas pela geometria.

| Grupo | Paredes | Vemos conserto aqui? |
|---|---:|---|
| Nossa parede preenche um trecho (canto, ombreira ou peitoril) que o IFC deixa vazio | 74 | Não vemos como |
| Camada da parede do IFC entra em pilar, laje, revestimento ou telhado | 24 | Não vemos como |
| Falta em vazio: peitoris e ombreiras inclinados, frestas | 20 | Causa não identificada |
| Sobreposta a outro elemento, quase sempre laje | 19 | Não vemos como |
| Topo do IFC 14 a 46 mm mais alto (empenas e muretas) | 16 | Não vemos como |
| Malha aberta no IFC de referência | 10 | Talvez, no `leitor_ifc` |
| Vão tirado de parede sem malha | 5 | Já corrigido, mas 4 ainda erram por outra causa |
| Parede reduzida a um toco no IFC | 1 | Não vemos como |

Nas de malha aberta, o "maior trecho errado" que a saída mostra (até 19.240 mm) é o comprimento inteiro da parede: ela não pôde ser medida.

**Quem está certo nesses casos?** O IFC traz, além do desenho, o volume que o Revit declara para cada parede. No protótipo, ele combinou com a nossa forma (até 0,5%) em 3.238 das 3.243 paredes. Entre as 169 erradas, em cerca de 129 combinou só com a nossa forma, em 35 com as duas e em 5 só com o desenho do IFC. É um indício de que parte da diferença nasce na exportação do IFC, e não na leitura. Não é prova: formas diferentes podem ter o mesmo volume, e o mesmo desencontro aparece em 925 paredes certas. Por isso essas paredes continuam contadas como erradas.

**Consequência:** provavelmente não dá para chegar a 100% nesta comparação. Em 10 paredes o desenho do IFC vem aberto, e em cerca de 129 o volume declarado não combina com o desenho do próprio IFC.

## 6. Amostras da Autodesk

As 12 abriram, dentro de 180 s e 2 GB. Nelas não há IFC para comparar.

| Arquivo | Ano | Paredes da malha | Calculadas | Malha difere do cálculo | Tempo (s) | Pico (MB) |
|---|---|---:|---:|---:|---:|---:|
| 1 a 4 | 2016 a 2022 | 0 | 47 cada | 0 | 1,7 a 2,1 | 165 a 189 |
| 5 | 2023 | 45 | 2 | 0 | 3,9 | 232 |
| 6 | 2024 | 402 | 16 | 50 | 70,1 | 1.151 |
| 7 | 2024 | 1.033 | 45 | 94 | 46,4 | 997 |
| 8 | 2024 | 27 | 11 | 1 | 9,7 | 331 |
| 9 | 2024 | 58 | 0 | 3 | 7,5 | 319 |
| 10 | 2024 | 138 | 8 | 2 | 12,5 | 405 |
| 11 | 2024 | 45 | 2 | 0 | 6,6 | 230 |
| 12 | 2024 | 9 | 0 | 0 | 2,0 | 154 |

- A leitura da malha custa de 0,1 a 3 s por arquivo.
- Nos 23 arquivos só mudaram as paredes da malha e 48 lajes de patamar, e nenhum vínculo de vão se perdeu.
- Com um arquivo estragado de propósito, em 40 casos e depois repetindo com 400, nenhum abriu com menos elementos sem avisar. Dos 400, 149 abriram, e 13 deles com parede em malha.
- **Memória em sequência.** Lendo vários projetos no mesmo processo, a memória de um fica retida e soma no pico do seguinte: o arquivo 8 foi de 331 MB a 2.118 MB. O teste agora usa um processo por arquivo. O programa vai precisar do mesmo cuidado antes da R2.

## 7. Limites

- Valem as ressalvas da R0: poucos edifícios, uma só fonte, e o autor da `rvt` usou estes mesmos projetos.
- O desenho salvo pode estar desatualizado se o projeto foi gravado sem regenerar a vista. A leitura lista as paredes em que ele difere do cálculo em mais de 5 mm de base, topo ou espessura.
- As quantidades do IFC gerado não mudam. Nos 7 projetos, o volume é igual ao da malha em todas as 3.047 paredes que o trazem, e o comprimento difere em 1 de 303.
- Quem lê só o IFC gerado não chega da porta à parede da malha. A R1 precisa usar o vínculo do relatório.
