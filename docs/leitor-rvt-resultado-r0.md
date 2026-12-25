# Leitor de RVT, prova R0: resultado

Status: medido em 22/12/2026, com a biblioteca `rvt` 0.29.0 (fixada em `=0.29.0`). Aprovação da prova: card de 22/12/2026, 18:48 UTC ("Aprovar as duas provas").

> Atualização de 25/12/2026: a biblioteca passou para a 0.31.0, e o contorno calculado voltou a ser o padrão, agora conferido pela malha. Os números atuais estão em [leitor-rvt-resultado-v031.md](leitor-rvt-resultado-v031.md). O que segue é o registro da 0.29.0.

> Atualização de 23/12/2026: as paredes passaram a sair da malha que o Revit salva no arquivo. Os números de parede deste documento são os de antes. Os novos estão em [leitor-rvt-resultado-r0b.md](leitor-rvt-resultado-r0b.md).

Amostras: o plano (linhas 85 e 97) deixava as da Autodesk de fora até o parecer jurídico. O Felipe liberou o uso depois, em mensagem de 22/12/2026, 18:49 UTC ("Usar a amostra da Autodesk"), só para teste interno. Os pares com IFC do Revit não estavam na lista do plano: são do conjunto BIM4LCA, do VTT (nordicsustainableconstruction.com, dados em cris.vtt.fi), sob CC BY-SA 4.0. Nada disso está no repositório.

Veredito: o Revit 2024 foi **reprovado** pelos critérios do plano. As versões 2016, 2019, 2021, 2022 e 2023 **não foram medidas**. O pacote `leitor_rvt` não é usado pelo programa.

## 1. Veredito

- **Revit 2024: reprovado.** Nenhum dos 11 pares de projetos passa em todos os critérios da seção 2.
- **Revit 2016, 2019, 2021, 2022 e 2023: não medidas.** Há um arquivo de cada versão, mas não há IFC exportado pelo Revit do mesmo arquivo para comparar. Nessas versões só foram medidas a leitura e a robustez.
- **Revit 2017, 2018, 2020, 2025, 2026 e 2027: sem arquivo nenhum.**
- O pacote não é usado pelo programa. Nenhum outro pacote depende de `leitor_rvt`, e o `app` não o liga.
- O que fazer com cada versão é escolha do Felipe, por card, com os números na mão. As opções são abrir com aviso ou recusar o arquivo.

## 2. Critérios

Copiados do plano da R0 (`gravar-dwg-ler-revit/plano.md`, linha 100):

> Aprovada para uma versão do Revit se, em pelo menos 3 arquivos dessa versão: nenhuma queda; mesmos níveis, com cota dentro de 1 mm; pelo menos 95% das paredes, lajes, portas, janelas e cômodos do IFC do Revit casados; nos casados, envelope dentro de 5 mm e, nas paredes nativas dos dois lados, eixo e comprimento dentro de 5 mm; todo elemento aproximado marcado no diagnóstico. Versão com menos de 3 arquivos fica "não medida".

Pelo mesmo plano (linha 99), dois elementos casam quando têm a mesma classe, o mesmo nível e o centro do envelope a menos de 50 mm.

Como a comparação aplica isso:

- Casado fora de 5 mm reprova, mesmo que a leitura o tenha marcado como aproximado. O aviso não conserta a medida.
- Critério sem dado reprova. Um par sem portas, ou sem parede nativa dos dois lados, não prova que o leitor acerta portas ou eixos.
- "Erro silencioso" é o elemento fora da tolerância (longe demais para casar, ou casado fora de 5 mm) que a leitura não marcou como aproximado. É o pior caso, porque quem usa não tem como desconfiar.

## 3. Robustez: aprovada

Foram usados 12 projetos de amostra da Autodesk, de 2016 a 2024.

- Os 12 abriram. Nenhum deu panic.
- Maior tempo de leitura: 85,31 s (arquivo 6), com a máquina ocupada.
- Maior pico de memória da leitura: 1.619 MB (arquivo 7).
- O `leitor_ifc` abriu os 12 IFC gerados, sem falha por elemento.
- O teste `projetos_reais_abrem_em_menos_de_180_s_e_o_ifc_abre` passou. O limite de 180 s vale para cada arquivo.
- Nos testes de estragos, 3.000 casos sobre as amostras sintéticas e 40 casos sobre um projeto real não causaram nenhuma queda. As amostras sintéticas não têm elementos, então os 3.000 casos provam a leitura do contêiner; só os 40 exercitam os elementos (ver `tests/estragados.rs` e `tests/reais_estragados.rs`).
- **Nos 40 casos, nenhum abriu com menos elementos sem avisar.** Dos 40 casos sobre o projeto real, 27 foram recusados como danificados e 13 abriram. Na primeira medição, 6 desses 13 vinham com menos elementos que o original e nenhum sinal, porque o `leitor_rvt` não traduzia todos os avisos da `rvt`. Depois da correção, todos os casos com menos elementos trazem sinal de leitura incompleta. O teste só conta elementos: forma ou posição alterada pelo estrago não foi conferida.
- **Cancelamento.** Com limite de 1 s no maior arquivo, o erro de tempo voltou em 1,11 s, mas a leitura em segundo plano só parou 35,40 s depois do começo. Até lá, outra leitura é recusada.

Tabela por arquivo. Os números vêm da saída do teste `reais` (ano, elementos, com forma, níveis, aproximados, tempo, pico e o resultado do `leitor_ifc`). Os nomes dos arquivos não aparecem na saída.

| Arquivo | Ano | Elementos | Com forma | Níveis | Aproximados | Tempo (s) | Pico (MB) | Com malha no `leitor_ifc` | Sem malha no `leitor_ifc` | Aberturas não geradas | Sinais de incompleto |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 2016 | 467 | 458 | 6 | 411 | 1,98 | 297 | 458 | 0 | 29 | 0 |
| 2 | 2019 | 467 | 458 | 6 | 411 | 1,84 | 308 | 458 | 0 | 29 | 0 |
| 3 | 2021 | 467 | 458 | 6 | 411 | 1,94 | 317 | 458 | 0 | 29 | 0 |
| 4 | 2022 | 467 | 458 | 6 | 411 | 2,39 | 318 | 458 | 0 | 29 | 0 |
| 5 | 2023 | 467 | 458 | 6 | 44 | 3,63 | 344 | 458 | 0 | 29 | 0 |
| 6 | 2024 | 2.605 | 2.550 | 12 | 470 | 85,31 | 1.343 | 2.549 | 1 | 87 | 1 |
| 7 | 2024 | 6.230 | 6.152 | 18 | 586 | 43,52 | 1.619 | 6.102 | 0 | 275 | 1 |
| 8 | 2024 | 377 | 377 | 11 | 45 | 7,74 | 1.220 | 374 | 1 | 51 | 0 |
| 9 | 2024 | 1.289 | 1.284 | 12 | 133 | 7,40 | 1.153 | 1.284 | 0 | 7 | 2 |
| 10 | 2024 | 5.682 | 5.643 | 5 | 212 | 10,81 | 1.095 | 5.643 | 0 | 108 | 0 |
| 11 | 2024 | 467 | 455 | 6 | 59 | 6,47 | 1.172 | 455 | 0 | 33 | 0 |
| 12 | 2024 | 455 | 453 | 0 | 6 | 2,58 | 1.138 | 453 | 0 | 0 | 1 |

Pontos que pedem atenção:

- **Arquivos 7 e 8.** A leitura conta 6.152 e 377 elementos com forma, e o `leitor_ifc` achou 6.102 com malha no 7 e 375 no 8 (374 com malha e 1 sem). A diferença é de 50 e 2. A explicação mais provável é contagem de aberturas (vãos), que o `leitor_ifc` não gera nesses arquivos, mas isso não foi confirmado: nos outros arquivos também há aberturas não geradas, e lá as contas fecham. Fica para a R1.
- **Arquivos 6, 7, 9 e 12 trazem sinal de incompleto.** Nos arquivos 6 e 9, a varredura atingiu um limite da biblioteca. Nos arquivos 7 e 9, a busca de áreas não conseguiu interpretar 14.792 e 2.932 registros, então podem faltar áreas do projeto. Esses números não são de elementos perdidos. No arquivo 12, nenhum pavimento foi recuperado: os elementos foram lidos, mas sem pavimento.
- **Arquivo 6.** Um elemento sem malha no IFC. O `leitor_ifc` não relatou falha por elemento.

## 4. Fidelidade, Revit 2024

São 11 pares: um arquivo `.rvt` e o IFC exportado pelo próprio Revit do mesmo arquivo. Os dois passam pelo `leitor_ifc` e são comparados. Os números vêm do exemplo `comparar`, um par por vez, e foram somados fora do repositório.

Os pares são chamados aqui de "habitação" e "escritório". Cada par também indica o material (concreto ou madeira), a fase (licenciamento ou como construído) e se é "terreno". Cada célula mostra casados sobre total e a porcentagem. Onde o total é zero, a célula mostra "0/0 (—)".

| # | Par (nome no conjunto) | Tipo | Paredes | Lajes | Portas | Janelas | Cômodos | Erros silenciosos | Atributo `Elevation` que bate |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | Housing_Concrete_As-Built | habitação, concreto, como construído | 319/369 (86,4%) | 39/44 (88,6%) | 65/74 (87,8%) | 64/64 (100%) | 145/145 (100%) | 102 | 7/7 |
| 2 | Housing_Concrete_BuildingPermit | habitação, concreto, licenciamento | 295/345 (85,5%) | 38/40 (95,0%) | 65/74 (87,8%) | 65/65 (100%) | 144/144 (100%) | 70 | 7/7 |
| 3 | Housing_Terrain-Concrete_BuildingPermit | terreno, concreto, licenciamento | 14/14 (100%) | 1/3 (33,3%) | 0/0 (—) | 0/0 (—) | 8/8 (100%) | 0 | 3/3 |
| 4 | Housing_Terrain-Timber_BuildingPermit | terreno, madeira, licenciamento | 14/14 (100%) | 1/7 (14,3%) | 0/0 (—) | 0/0 (—) | 8/8 (100%) | 0 | 3/3 |
| 5 | Housing_Timber_As-Built | habitação, madeira, como construído | 278/367 (75,7%) | 37/38 (97,4%) | 69/76 (90,8%) | 64/64 (100%) | 142/147 (96,6%) | 128 | 7/7 |
| 6 | Housing_Timber_BuildingPermit | habitação, madeira, licenciamento | 277/355 (78,0%) | 37/38 (97,4%) | 69/76 (90,8%) | 65/65 (100%) | 125/145 (86,2%) | 111 | 7/7 |
| 7 | Office_Concrete_As-Built | escritório, concreto, como construído | 556/607 (91,6%) | 63/63 (100%) | 269/269 (100%) | 269/269 (100%) | 306/308 (99,4%) | 114 | 9/9 |
| 8 | Office_Concrete_BuildingPermit | escritório, concreto, licenciamento | 489/589 (83,0%) | 63/63 (100%) | 269/269 (100%) | 265/265 (100%) | 306/308 (99,4%) | 173 | 9/9 |
| 9 | Office_Terrain_Concrete_BuildingPermit | terreno, escritório, concreto, licenciamento | 2/2 (100%) | 0/0 (—) | 0/0 (—) | 0/0 (—) | 9/9 (100%) | 0 | 2/2 |
| 10 | Office_Terrain_Timber_BuildingPermit | terreno, escritório, madeira, licenciamento | 2/2 (100%) | 0/0 (—) | 0/0 (—) | 0/0 (—) | 9/9 (100%) | 0 | 2/2 |
| 11 | Office_Timber_As-Built | escritório, madeira, como construído | 477/611 (78,1%) | 58/59 (98,3%) | 266/266 (100%) | 265/265 (100%) | 303/306 (99,0%) | 221 | 9/9 |
| | **Total** | | **2.723/3.275 (83,1%)** | **337/355 (94,9%)** | **1.072/1.104 (97,1%)** | **1.057/1.057 (100%)** | **1.505/1.537 (97,9%)** | **919** | **65/65** |

Leitura da tabela:

- **Nenhum dos 11 pares passa em todos os critérios.** Em todos, a cota dos pavimentos sai zero (ver abaixo). Todos falham também por falta de dado: nenhum tem parede nativa dos dois lados, e os quatro de terreno não têm portas nem janelas (os dois de escritório também não têm lajes).
- **Paredes.** Nos sete projetos grandes (habitação e escritório), nenhum chega a 95% de paredes casadas. A faixa vai de 75,7% a 91,6%. Os quatro pares de terreno têm poucas paredes, de 2 a 14.
- **Erros silenciosos: 919 elementos.** São 862 paredes, 47 lajes, 6 cômodos e 4 portas. Pela fonte da forma na biblioteca: `partition_element_record_join_trimmed` 469, `partition_wall_centreline_layer_joins` 314, `partition_wall_centreline` 71, `partition_landing_slab` 47 e `saved_graphics_mesh` 18.
- **Casados fora de 5 mm: 360 de 6.694.** São 310 paredes e 47 lajes sem aviso, e 3 cômodos marcados como aproximados.
- **Por que as paredes erram.** O Revit não guarda o contorno final da parede. Ele guarda o eixo, a espessura e as regras de encontro com as vizinhas, e calcula o contorno a partir disso: num canto, uma parede avança até a face da outra e a outra recua. Quem lê o arquivo precisa refazer essa conta. Se a biblioteca escolhe a regra certa, o resultado é praticamente exato. Se escolhe a errada, a ponta da parede fica longe por algo da ordem da espessura da vizinha, ou seja, dezenas a centenas de milímetros. Por isso o erro não é uma imprecisão espalhada, e afrouxar a tolerância não ajudaria.
- **Como as diferenças se distribuem.** Dos 6.694 elementos casados, de todas as classes, 6.207 diferem até 1 mm, 127 de 1 a 5 mm, 12 de 5 a 10 mm, 128 de 10 a 50 mm e 220 mais de 50 mm. A mediana de cada par fica entre 0,002 e 0,003 mm. Os 127 do meio estão todos nos três escritórios grandes.
- **Leitura incompleta.** Os três escritórios grandes trazem o aviso de que a varredura atingiu um limite. Nos três, o limite atingido é o de bytes por registro (`max_per_record_decode_bytes`, 1 MiB no padrão da biblioteca). Num deles (concreto, como construído), aumentar esse limite para 256 MiB fez o aviso sumir e não mudou o resultado: as mesmas 556 de 607 paredes e os mesmos 114 erros silenciosos. Ou seja, nesse projeto o limite não explica os erros. O padrão foi mantido na prova; a R1 decide se vale aumentar.
- **Exemplos conferidos à mão.** Num caso, o Revit prolonga a parede 405 mm até a parede vizinha, e a biblioteca não prolonga. Em outro caso, a biblioteca passa 59 mm do ponto certo.
- **Cota dos pavimentos: sai 0 em todos.** A biblioteca põe a altura só no atributo `Elevation` e deixa o posicionamento do pavimento em zero. O atributo bate com o do Revit em 65 de 65 pavimentos, medido em relação ao pavimento mais baixo de cada par, que serve de base e não entra na conta. Isso não desloca os elementos na altura: a posição deles não depende desse campo zerado. Um conserto pequeno do nosso lado, na R1, resolve isso: levar o `Elevation` para o posicionamento, ou o `leitor_ifc` usar o `Elevation` quando o posicionamento for zero.
- **Paredes nativas: nenhuma, de nenhum dos lados, nos 11 pares.** No nosso leitor, o motivo principal é a cota zero (base fora do piso do pavimento). No IFC do Revit, o corpo da parede vem em malha, em várias camadas ou com um perfil que o `leitor_ifc` não lê. Por isso, eixo e comprimento de parede nativa **não foram medidos**.
- **Este conjunto não consegue aprovar nenhuma versão da biblioteca.** Como o IFC do Revit chega sem parede nativa nos 11 pares, por limite do nosso `leitor_ifc`, o critério de eixo e comprimento fica sempre sem dado, por melhor que a `rvt` fique. Antes de repetir a prova para aprovar, é preciso o `leitor_ifc` ler essas paredes, ou ter outros pares, ou o Felipe rever o critério.

## 5. Versões antigas

- Nas versões de 2016 a 2022, 411 dos 467 elementos do projeto de amostra saem como caixa (aproximados). O relatório marca cada um deles.
- Na versão de 2023 são 44. No projeto de 467 elementos da versão de 2024 (arquivo 11), são 59.
- A biblioteca só lê a malha salva de 2023 em diante.
- A opção `SavedMeshChoice::All` não mudou o resultado nos quatro arquivos de 2016 a 2022: continuam 411 aproximados.

## 6. A biblioteca está melhorando

A versão ainda não publicada (commit 1fc740f5 do rvt-rs, que também se diz 0.29.0) foi medida nos mesmos 11 pares. Os resultados estão abaixo.

| Totais | Paredes | Lajes | Portas | Janelas | Cômodos | Erros silenciosos |
|---|---|---|---|---|---|---|
| v0.29.0 | 2.723/3.275 (83,1%) | 337/355 (94,9%) | 1.072/1.104 (97,1%) | 1.057/1.057 (100%) | 1.505/1.537 (97,9%) | 919 |
| commit 1fc740f5 (não publicada) | 2.938/3.275 (89,7%) | 337/355 (94,9%) | 1.072/1.104 (97,1%) | 1.057/1.057 (100%) | 1.505/1.537 (97,9%) | 622 |

- Os dois escritórios de concreto passaram de 95%: 581/607 (95,7%) como construído e 560/589 (95,1%) licenciamento.
- As 622 da versão não publicada são um teto: ela foi medida a partir do IFC, sem a lista de aproximados, e parte pode estar marcada.
- Mesmo assim, a versão não publicada reprova. O total de paredes é 89,7%.
- Vale medir de novo quando sair a próxima versão, olhando primeiro as paredes casadas e os erros silenciosos. Para aprovar, falta resolver antes a medida de eixo (fim da seção 4). O comando está no README do crate (seção "Como repetir" abaixo).

## 7. Ressalvas

- (a) O autor da `rvt` desenvolveu usando estes mesmos 11 pares. Num projeto qualquer, o resultado tende a ser pior.
- (b) São variações de poucos edifícios, todos de uma só fonte.
- (c) Todos são do Revit 2024.
- (d) Nenhum arquivo de cliente entrou na prova.
- (e) Eixo e comprimento de parede não foram medidos em nenhum par.

## 8. Limites conhecidos

- Falta de memória e estouro de pilha derrubam o processo. Esses erros não são capturados pela proteção do `leitor_rvt`.
- Antes de ligar o leitor na R2, é preciso avaliar a leitura em um processo separado.
- A medida de pico de memória é do processo inteiro (VmHWM), não de uma leitura isolada.

## 9. Como repetir

Os comandos abaixo estão no README do crate (`crates/leitor_rvt/README.md`). Eles não foram executados de novo para esta redação.

Testes sem arquivos reais:

```
cargo test -p leitor_rvt --locked
```

Testes com arquivos reais, com a pasta indicada pela variável `LEITOR_RVT_REAIS`:

```
LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --locked --test reais --test reais_estragados -- --ignored --nocapture
```

Comparação de um arquivo com o IFC de referência:

```
cargo run -p leitor_rvt --example comparar -- <teste.ifc|teste.rvt> <referencia.ifc> [aproximados.txt] [--formato texto|json]
```

Os nomes que aparecem na seção 4 são os do conjunto público do VTT. Nome de arquivo de cliente nunca entra no repositório, e a saída dos testes mostra só "arquivo 1", "arquivo 2".
