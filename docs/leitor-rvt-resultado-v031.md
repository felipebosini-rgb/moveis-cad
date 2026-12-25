# Leitor de RVT com a rvt 0.31.0

Status: medido em 25/12/2026. Aprovação: card de 25/12/2026, 11:06 UTC ("Atualizar e escrever o plano"). Mesmas amostras e mesmas medidas da R0 ([leitor-rvt-resultado-r0.md](leitor-rvt-resultado-r0.md)) e da R0b ([leitor-rvt-resultado-r0b.md](leitor-rvt-resultado-r0b.md)). Nenhuma amostra está no repositório.

**As seções 1 a 7 são a medição de antes de duas mudanças aprovadas no mesmo dia:** a altura dos pavimentos e a parede contradita desenhada pelo desenho salvo. Os números de depois estão na [seção 8](#8-depois-altura-dos-pavimentos-e-paredes-contraditas).

## 1. Veredito

- **O Revit 2024 continua reprovado** pelo critério da R0. Nenhum dos 11 pares passa em tudo (seção 3).
- **As paredes melhoraram muito.** Comparando uma a uma com o IFC do Revit, 95,6% ficam dentro de 5 mm (3.101 de 3.243, nos 7 projetos grandes). Com a 0.29.0 eram 67,1%.
- **O padrão mudou:** a parede sai com o contorno calculado, e o desenho 3D que o Revit salvou no arquivo só confere. Desenhar por ele virou opção (`Paredes::PelaMalha`).
- **A leitura agora aponta paredes a conferir.** Quando o desenho salvo contradiz o cálculo, a parede está mesmo errada em 8 de cada 10 casos, e isso pega 87 das 142 erradas (61%). A lista inteira, com as que não têm comparação, pega 96 (68%), mas com muito alarme falso. **As outras 46 passam sem aviso** (seção 4).
- Só o Revit 2024 foi comparado com o IFC do Revit. As outras versões seguem não medidas. O pacote continua fora do programa.

## 2. Paredes, antes e depois

"Antes" é a 0.29.0 com as paredes pela malha, que era o padrão. "Agora" é a 0.31.0 com o padrão novo.

- **Uma a uma:** a caixa da parede difere até 5 mm da caixa dela no IFC do Revit.
- **Mesmo espaço:** o espaço que ela ocupa está ocupado por parede também no IFC do Revit, com tolerância de 10 mm (definição na R0b, seção 3).

| Projeto | Uma a uma, antes | Uma a uma, agora | Mesmo espaço, antes | Mesmo espaço, agora |
|---|---:|---:|---:|---:|
| Housing_Concrete_As-Built | 287/369 (77,8%) | 352/369 (95,4%) | 347/369 (94,0%) | 345/369 (93,5%) |
| Housing_Concrete_BuildingPermit | 257/345 (74,5%) | 333/345 (96,5%) | 322/345 (93,3%) | 321/345 (93,0%) |
| Housing_Timber_As-Built | 213/367 (58,0%) | 342/367 (93,2%) | 332/367 (90,5%) | 333/367 (90,7%) |
| Housing_Timber_BuildingPermit | 202/355 (56,9%) | 334/355 (94,1%) | 325/355 (91,5%) | 324/355 (91,3%) |
| Office_Concrete_As-Built | 462/607 (76,1%) | 591/607 (97,4%) | 593/607 (97,7%) | 584/607 (96,2%) |
| Office_Concrete_BuildingPermit | 458/589 (77,8%) | 569/589 (96,6%) | 580/589 (98,5%) | 561/589 (95,2%) |
| Office_Timber_As-Built | 297/611 (48,6%) | 580/611 (94,9%) | 576/611 (94,3%) | 560/611 (91,7%) |
| **Total dos 7** | **2.176/3.243 (67,1%)** | **3.101/3.243 (95,6%)** | **3.075/3.243 (94,8%)** | **3.028/3.243 (93,4%)** |
| Terrenos (4) | 31/32 | 32/32 | 32/32 | 28/32 |

- **O padrão novo perde 1,4 ponto no "mesmo espaço"** e ganha 28,5 pontos na medida uma a uma, que é a que serve para saber o comprimento de cada parede.
- Na 0.31.0, com as paredes pela malha, os totais quase não mudam: 2.175 uma a uma e 3.076 no mesmo espaço (94,9%).
- Os terrenos têm 14, 14, 2 e 2 paredes: não servem para concluir.

## 3. O critério da R0, por par

O critério pede, em pelo menos 3 arquivos da versão: cota dos pavimentos até 1 mm; 95% das paredes, lajes, portas, janelas e cômodos casados; os casados dentro de 5 mm; eixo e comprimento das paredes nativas até 5 mm; e todo aproximado marcado. Aqui valem as paredes **casadas**, como no plano original. Em negrito, o que reprova.

| Projeto | Paredes casadas | Casadas fora de 5 mm | Lajes | Portas | Janelas | Cômodos |
|---|---:|---:|---:|---:|---:|---:|
| Housing_Concrete_As-Built | 355/369 (96,2%) | **3** | **39/44 (88,6%)** | **67/74 (90,5%)** | 64/64 | 145/145 |
| Housing_Concrete_BuildingPermit | 334/345 (96,8%) | **1** | 38/40 (95,0%) | **67/74 (90,5%)** | 65/65 | 144/144 |
| Housing_Timber_As-Built | **348/367 (94,8%)** | **6** | 37/38 (97,4%) | **69/76 (90,8%)** | 64/64 | 142/147 (96,6%) |
| Housing_Timber_BuildingPermit | **336/355 (94,6%)** | **2** | 37/38 (97,4%) | **69/76 (90,8%)** | 65/65 | **125/145 (86,2%)** |
| Office_Concrete_As-Built | 598/607 (98,5%) | **7** | 63/63 | 269/269 | 269/269 | 306/308 (99,4%), **3 fora de 5 mm** |
| Office_Concrete_BuildingPermit | 573/589 (97,3%) | **4** | 63/63 | 269/269 | 265/265 | 306/308 (99,4%) |
| Office_Timber_As-Built | 589/611 (96,4%) | **9** | 58/59 (98,3%) | 266/266 | 265/265 | 303/306 (99,0%) |
| Housing_Terrain-Concrete_BuildingPermit | 14/14 | 0 | **1/3** | sem dado | sem dado | 8/8 |
| Housing_Terrain-Timber_BuildingPermit | 14/14 | 0 | **1/7** | sem dado | sem dado | 8/8 |
| Office_Terrain_Concrete_BuildingPermit | 2/2 | 0 | sem dado | sem dado | sem dado | 9/9 |
| Office_Terrain_Timber_BuildingPermit | 2/2 | 0 | sem dado | sem dado | sem dado | 9/9 |

O que falta, em todos os 11:

- **Cota dos pavimentos:** sai zero no posicionamento. O atributo `Elevation` bate em 65 de 65. **Resolvido depois** (seção 8).
- **Eixo e comprimento de parede nativa:** sem dado. O `leitor_ifc` não acha parede nativa em nenhum dos lados.

Os três escritórios grandes são os que chegam mais perto. Além desses dois pontos, falta neles:

- pôr dentro de 5 mm as 20 paredes casadas e os 3 cômodos (marcados como aproximados) que estão fora;
- corrigir 2 cômodos em cada um, os mesmos nos três, que saem num pavimento diferente do que têm no IFC do Revit, sem aviso.

Pelo "mesmo espaço", que a R0b usa para as paredes, só dois projetos grandes chegam a 95%, e a R0b pede três.

## 4. Paredes a conferir

A leitura compara cada parede calculada com o desenho salvo, e lista em `paredes_a_conferir`, com o motivo:

1. **Base, topo ou espessura** com mais de 5 mm de diferença.
2. **Comprimento** que o canto não explica. Em parede de uma peça só, qualquer ponta a mais de 5 mm: o IFC do Revit traz nela o próprio desenho salvo. Em parede de camadas, só quando o desenho **passa** da ponta calculada: ele termina na primeira camada que para, então parar antes é normal.
3. **Nenhum desenho salvo** para conferir.
4. **Já em malha:** a própria exportação desenhou a parede pelo desenho salvo. A conferência de comprimento não se aplica a ela; a diferença de altura ou espessura sai em `paredes_com_malha_divergente` (56 das 113).

Só os motivos 1 e 2 são uma comparação. Por projeto, com as erradas pela medida uma a uma:

| Projeto | Erradas | Apontadas (motivos 1 e 2) | Dessas, erradas | Certas apontadas à toa | Precisão | Cobertura |
|---|---:|---:|---:|---:|---:|---:|
| Housing_Concrete_As-Built | 17 | 20 | 16 | 4 | 80% | 94% |
| Housing_Concrete_BuildingPermit | 12 | 15 | 12 | 3 | 80% | 100% |
| Housing_Timber_As-Built | 25 | 22 | 18 | 4 | 82% | 72% |
| Housing_Timber_BuildingPermit | 21 | 18 | 14 | 4 | 78% | 67% |
| Office_Concrete_As-Built | 16 | 5 | 5 | 0 | 100% | 31% |
| Office_Concrete_BuildingPermit | 20 | 6 | 5 | 1 | 83% | 25% |
| Office_Timber_As-Built | 31 | 19 | 17 | 2 | 89% | 55% |
| Terrenos (4) | 0 | 0 | 0 | 0 | - | - |
| **Total** | **142** | **105** | **87** | **18** | **83%** | **61%** |

A mesma conta com os outros motivos, nos 11 projetos. A mesma parede (mesmo GlobalId) aparece em várias versões do mesmo prédio, e um erro dela conta várias vezes. Por isso a segunda metade da tabela conta cada parede uma vez só:

| Motivos | Apontadas | Dessas, erradas | Precisão | Cobertura | Sem repetir: apontadas | Dessas, erradas | Precisão | Cobertura |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1. Altura ou espessura | 65 | 64 | 98% | 45% | 27 | 27 | 100% | 31% |
| 2. Comprimento | 40 | 23 | 58% | 16% | 28 | 21 | 75% | 24% |
| 3. Sem desenho | 14 | 3 | 21% | 2% | 10 | 3 | 30% | 3% |
| 4. Já em malha | 113 | 6 | 5% | 4% | 63 | 5 | 8% | 6% |
| **1 e 2** | **105** | **87** | **83%** | **61%** (87 de 142) | **53** | **47** | **89%** | **54%** (47 de 87) |
| 1, 2 e 4 | 218 | 93 | 43% | 65% | 115 | 52 | 45% | 60% |
| **Lista inteira** | **232** | **96** | **41%** | **68%** (96 de 142) | **125** | **55** | **44%** | **63%** (55 de 87) |

Sem repetir, a parede conta como apontada certa quando está apontada e errada no mesmo projeto, em pelo menos um deles.

- **O motivo 1 é o forte.** Em 38 das 65 o cálculo erra a base ou o topo em mais de 1 m (até 8,4 m).
- **O motivo 4 quase não acha erro:** está na lista porque o comprimento não foi conferido, não porque a parede pareça errada. Nos pares, elas erraram quase tanto quanto as outras (5,3% contra 4,3%). Quem mostrar a lista deve separar os motivos.
- **Estar fora da lista não é garantia.** Das 142 erradas, 55 escapam dos motivos 1 e 2: 46 foram comparadas e aprovadas, 6 já estavam em malha e 3 não têm desenho salvo. Nas 46 aprovadas, ou o desenho salvo concorda com o cálculo e o IFC é que difere, ou ele para antes da ponta, como faz nos cantos certos. Não achamos regra que separe essas das certas.
- Parar antes da ponta é o normal: acontece em 1.056 das 1.775 paredes de camadas (59%), e 986 dessas estão certas.
- Outras regras que testamos ficaram piores. Apontar qualquer diferença de comprimento acha 92 das erradas, mas aponta 1.093 paredes. Comparar pelo "mesmo espaço" acha 91 e aponta 273.
- **A regra foi escolhida e medida nestes mesmos projetos**, que são poucos edifícios repetidos. Num projeto novo a precisão pode ser outra.
- Parede em arco ou de seção afunilada (mais grossa embaixo) não aparece nos pares. Na amostra 7 da Autodesk, o desenho salvo contradiz 16 das 24 em arco e 7 das 21 afuniladas, e não sabemos quantas são alarme falso.

**Decidido.** Nas 65 do motivo 1, o desenho salvo acerta a caixa inteira em 33, e o cálculo em 1. O Felipe aprovou em 25/12/2026 (card das 14:11 UTC) usar o desenho salvo só nessas. O resultado está na seção 8.

## 5. O que mais mudou na 0.31.0

- **Lajes de patamar:** a calculada basta. As 47 que a R0b desenhava pela malha agora saem dentro de 5 mm sem ela.
- **Anos com desenho salvo:** a biblioteca agora o lê de 2015 a 2027; antes, de 2023 a 2027. No projeto de amostra de 2016 a 2022, os elementos em caixa caíram de 411 para 47.
- **Guarda-corpo e terreno sem desenho salvo** saem **sem forma**, em vez de uma caixa enganosa. Viram sinal de leitura incompleta: 1 guarda-corpo em cada escritório grande e de 4 a 13 terrenos em cada par de terreno.
- **Mais fontes marcadas como caixa:** montante e painel girados e viga pela caixa do registro já existiam na 0.29.0 e escapavam da nossa lista de aproximados. Nenhuma aparece nas amostras.
- **Elementos sem desenho próprio saem do IFC.** A biblioteca tira a família cujo desenho salvo é vazio: a feita só de outras famílias, que saem cada uma por si, e a que só recorta. O relatório conta (`sem_desenho_proprio`) e avisa, sem tratar como falta. Nos 11 pares foram 45, e nenhum está no IFC do Revit. Nas amostras: 853 no arquivo 6, 131 no 9 e 3 no 8. No 6, 5 deles saíam como parede na 0.29.0, e não temos o IFC do Revit para confirmar.
- **Dois totais caíram, por motivos diferentes.** Os elementos com forma do arquivo 8 foram de 377 para 374: são os 3 sem desenho próprio. Os do arquivo 10 foram de 5.643 para 5.640, e não é por isso: são 3 telhados de vidro, que agora saem pelas partes (54 perfis e vidros cada, todos com forma) e ficam sem forma própria. Eles ainda contam entre os aproximados, por isso a coluna "em caixa" do arquivo 10 subiu de 212 para 215.
- **Arquivo cortado** (copiado pela metade) agora sai como danificado. Sem o ajuste, a mensagem falaria em limite de tamanho.
- **O aumento de "elementos sem malha" no `leitor_ifc` não é perda.** São os eixos de construção (`IfcGrid`), que a 0.31.0 passou a exportar e que só têm linhas. No arquivo 6 são 36, mais 1 parede que os próprios vãos tomam inteira. No 8 são 11, mais 1 parede, cuja causa não investigamos; nos outros, só eixos. Continua sem causa confirmada a diferença já anotada na R0: 50 elementos com forma no arquivo 7 e 2 no 8 não chegam ao `leitor_ifc` com malha.

## 6. Amostras da Autodesk

As 12 abriram dentro de 180 s e 2 GB, e o `leitor_ifc` leu os 12 IFC sem falha por elemento. Não há IFC do Revit para comparar.

| Arquivo | Ano | Em caixa, 0.29.0 e agora | Paredes calculadas | Já em malha | A conferir: altura ou espessura / comprimento / sem malha | Tempo (s) | Pico (MB) |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 e 2 | 2016, 2019 | 411, 47 | 47 | 0 | 1 / 6 / 0 | 2,9 a 3,1 | 240 a 245 |
| 3 e 4 | 2021, 2022 | 411, 47 | 47 | 0 | 0 / 7 / 0 | 3,0 | 262 a 263 |
| 5 | 2023 | 44, 38 | 45 | 2 | 0 / 2 / 0 | 3,0 | 266 |
| 6 | 2024 | 470, 274 | 375 | 38 | 34 / 35 / 11 | 53,3 | 1.596 |
| 7 | 2024 | 586, 576 | 1.059 | 19 | 58 / 51 / 45 | 32,2 | 996 |
| 8 | 2024 | 45, 42 | 31 | 7 | 1 / 0 / 11 | 6,8 | 413 |
| 9 | 2024 | 133, 22 | 26 | 32 | 1 / 0 / 0 | 6,8 | 480 |
| 10 | 2024 | 212, 215 | 145 | 1 | 0 / 2 / 8 | 7,5 | 379 |
| 11 | 2024 | 59, 50 | 45 | 2 | 0 / 1 / 0 | 5,1 | 285 |
| 12 | 2024 | 6, 6 | 9 | 0 | 0 / 0 / 0 | 2,0 | 182 |

- **A memória subiu.** O arquivo 6 foi de 1.151 MB na R0b para 1.596 MB. Ainda cabe nos 2 GB, com folga menor.
- A conferência custa até cerca de 2 s por arquivo.
- Nos 12, o modo padrão não mudou nenhuma peça em relação ao cálculo puro, e nenhum vínculo de vão se perdeu, nem no padrão nem com `PelaMalha`.
- Com um arquivo estragado de propósito em 400 casos, cada um lido nos dois modos que usam a malha, nada caiu, e nenhum abriu com menos elementos sem avisar. Em 13 casos a conferência das paredes chegou a rodar. Os 400 rodaram antes das últimas correções; depois delas repetimos 40, em que ela não chegou a rodar.

## 7. Ressalvas

- **O autor da `rvt` afina a biblioteca nestes mesmos 11 pares.** Num projeto novo o cálculo pode errar muito mais. É por isso que a malha continua lida, como conferência.
- São variações de poucos edifícios, de uma só fonte, todas do Revit 2024.
- A conferência depende do desenho salvo, que pode estar desatualizado se o projeto foi gravado sem regenerar a vista.
- O pacote publicado da 0.31.0 não traz lista de mudanças. O que mudou foi levantado comparando o código das duas versões.
- A origem dos números das seções 4 e 5 está guardada fora do repositório, em `resultados/v0.31-final/` (`numeros.txt`, `composicao.txt`, `produtos-029-031.txt`, `telhados-e-tirados.txt` e `sem-desenho-pares.txt`), com os programas que os geraram.
- Como repetir: README do pacote (`crates/leitor_rvt/README.md`).

## 8. Depois: altura dos pavimentos e paredes contraditas

Medido em 25/12/2026, nos mesmos 11 pares e 12 amostras. O Revit 2024 **continua reprovado** pelo critério da R0: portas, cômodos, lajes e paredes casadas fora de 5 mm seguem como falta, e parede nativa segue sem dado no IFC do Revit.

**Altura dos pavimentos.** A posição do pavimento agora leva a `Elevation`, nos três modos.

- Nos 11 pares, todos os pavimentos têm a mesma cota do IFC do Revit.
- Nenhum elemento saiu do lugar: 67.131 com malha nos 23 arquivos, diferença zero na caixa.
- O `leitor_ifc` passou a reconhecer paredes nativas do nosso IFC, porque a base delas agora está no piso do pavimento: 241 de 607 no Office_Concrete_As-Built e 158 de 369 no Housing_Concrete_As-Built, onde antes não achava nenhuma. **Reconhecida não quer dizer certa:** 70 dessas 158 saem com o comprimento e a espessura trocados (41 de 88 no Office_Timber_As-Built), porque a `rvt` grava parte das paredes com a espessura no X. O conserto é uma opção do `leitor_ifc`, em outro PR.
- Usar o desenho salvo nas contraditas (abaixo) tira 4 nativas nas amostras: Snowdon Architectural 91 para 89, DACH 8 para 7, Facades 3 para 2.
- Custa até 0,7 s nos arquivos maiores, sem subir o pico de memória.

**Paredes contraditas.** A parede em que o desenho salvo contradiz a base, o topo ou a espessura calculada sai pelo desenho salvo. São 65 nos 11 pares, e as que ficam com a caixa certa passam de 1 para 33. Nenhum projeto piorou em nenhuma das duas medidas:

| Projeto | Trocadas | Uma a uma, antes | Uma a uma, depois | Mesmo espaço, antes | Mesmo espaço, depois |
|---|---:|---:|---:|---:|---:|
| Housing_Concrete_As-Built | 13 | 352/369 (95,4%) | 357/369 (96,7%) | 345/369 (93,5%) | 351/369 (95,1%) |
| Housing_Concrete_BuildingPermit | 12 | 333/345 (96,5%) | 338/345 (98,0%) | 321/345 (93,0%) | 326/345 (94,5%) |
| Housing_Timber_As-Built | 18 | 342/367 (93,2%) | 351/367 (95,6%) | 333/367 (90,7%) | 342/367 (93,2%) |
| Housing_Timber_BuildingPermit | 14 | 334/355 (94,1%) | 341/355 (96,1%) | 324/355 (91,3%) | 332/355 (93,5%) |
| Office_Concrete_As-Built | 1 | 591/607 (97,4%) | 592/607 (97,5%) | 584/607 (96,2%) | 585/607 (96,4%) |
| Office_Concrete_BuildingPermit | 0 | 569/589 (96,6%) | 569/589 (96,6%) | 561/589 (95,2%) | 561/589 (95,2%) |
| Office_Timber_As-Built | 7 | 580/611 (94,9%) | 585/611 (95,7%) | 560/611 (91,7%) | 562/611 (92,0%) |
| **Total dos 7** | **65** | **3.101/3.243 (95,6%)** | **3.133/3.243 (96,6%)** | **3.028/3.243 (93,4%)** | **3.059/3.243 (94,3%)** |
| Terrenos (4) | 0 | 32/32 | 32/32 | 28/32 | 28/32 |

- **Casadas:** de 3.133 para 3.173 nos 7 projetos. Entre as casadas, as fora de 5 mm sobem de 32 para 40: nos dois Housing_Concrete, paredes que nem casavam agora casam, ainda com erro.
- **A lista de paredes a conferir não mudou**, mas agora aponta mais parede certa: pelos motivos 1 e 2, são 105 apontadas e 55 delas erradas (52%), contra 87 (83%) antes. Das 110 que ainda estão erradas, ela pega 55 (50%), e 32 das trocadas estão entre elas. A lista inteira deixa de fora 46 das 110, cerca de 4 em cada 10.
- **Vãos sem corte no IFC:** 11, em 8 paredes dos pares (5 com porta, nenhum com janela, 6 sem nada). Nas amostras da Autodesk são 10, em 8 paredes (2 com porta, 7 com janela, 1 sem nada). A malha já traz o furo, e o vínculo está no relatório.
- Nas amostras da Autodesk são 96 trocadas, 92 delas nos arquivos 6 e 7. Sem o IFC do Revit, não dá para dizer se melhoraram. No arquivo 7 a seção 4 já suspeitava de alarme falso em parede em arco ou de seção afunilada, e essas também são trocadas.
