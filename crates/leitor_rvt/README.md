# leitor_rvt

Leitura de projetos do Revit (`.rvt`), só leitura. Abre o arquivo com a biblioteca `rvt` (Apache-2.0, fixada em `=0.31.0`),
dentro de limites de tamanho, memória e tempo, e entrega o projeto como IFC4 em memória, que o `leitor_ifc` lê.

## O que é

- Uma **prova**: mede o que a `rvt` lê de verdade em projetos reais, antes de qualquer tela ou de qualquer conversão.
- Uma leitura protegida: arquivo que não é Revit, versão não lida, panic da biblioteca, tempo esgotado e tamanho
  acima do limite viram erro com mensagem em português.
- Faltas que a biblioteca informa (orçamento de trabalho, limite de varredura, gráficos salvos, tabela de elementos,
  pavimentos, áreas, fases ou escadas de vários pavimentos não lidos, registros de
  elemento sem dono declarado, guarda-corpos e terrenos deixados sem forma) não viram erro: entram em `incompleto`, em português, e a leitura segue `Ok`. Parada que
  a biblioteca não informa não aparece em lugar nenhum.

## O que não é

- **Prova; o programa entregue não usa.** Só o `app` depende deste, e só com a chave `rvt`, desligada por padrão ([docs/leitor-rvt-processo.md](../../docs/leitor-rvt-processo.md)).
- Não grava RVT, não lê famílias `.rfa`, não lê parâmetros com nome e não lê instalações (MEP).
- Não mede fidelidade por conta própria: a confiança de cada versão é o que a matriz da `rvt` declara, não uma medição daqui.

## Altura dos pavimentos

A `rvt` 0.31.0 escreve a altura do pavimento só no atributo `Elevation` e deixa a posição dele no zero. O `leitor_ifc` confia
na posição, como o IFC manda, e acharia que as paredes de cima flutuam. Depois da escrita, `src/pavimentos.rs` põe a altura na
posição do pavimento e a desconta de tudo o que tem essa posição como pai. **Nenhum elemento sai do lugar**, e vale nos três
modos de `Paredes`.

- O que é relativo a um elemento (o vão na parede) desce com ele e não é descontado de novo. Elemento sem pavimento não muda.
- Só age no pavimento que está no zero: se uma versão nova da biblioteca já o puser na altura, nada muda.
- Com qualquer coisa fora do que a `rvt` escreve, o IFC **inteiro** fica como estava, com um aviso no relatório.
- Conta no limite do IFC gerado e para quando a leitura é cancelada.

## Paredes: calculadas e conferidas pela malha salva

A `rvt` calcula o contorno da parede pelo eixo e pelas regras de encontro, e às vezes erra. O arquivo também guarda a malha
3D que o Revit desenhou por último. Depois da exportação, uma segunda passada lê essa malha (`src/malha_salva.rs`).
`Opcoes::paredes` diz para quê:

| `Paredes` | O que faz |
|---|---|
| `CalculadaConferida` (padrão) | A parede fica com o contorno calculado, e a malha confere. O que não confere vai para `paredes_a_conferir`. Só a parede em que a malha contradiz a **base, o topo ou a espessura** é desenhada por ela. |
| `PelaMalha` | Paredes e lajes de patamar em `partition_landing_slab` são desenhadas pela malha. |
| `SoCalculada` | A malha não é lida de novo, e nenhum corte de vão sai do IFC. Serve para comparar. |

O padrão mudou com a 0.31.0. Nos 7 projetos grandes de 2024 comparados com o IFC do Revit, parede por parede, o cálculo
acerta 95,6% dentro de 5 mm, e a malha 67,1%, porque reparte os cantos de outro jeito. Pelo espaço ocupado as duas ficam
perto (93,4% e 94,9%). Com a parede contradita desenhada pela malha, o padrão chega a 96,6% e 94,3%. Números, por projeto: [docs/leitor-rvt-resultado-v031.md](../../docs/leitor-rvt-resultado-v031.md).

- **A parede contradita na altura ou na espessura** entra em `paredes_da_malha`, sai de `paredes_calculadas` e continua em
  `paredes_a_conferir`, com o motivo e a diferença em mm. Propriedades, quantidades e vãos dela seguem a regra das paredes da
  malha, abaixo. Se a malha não servir para desenhar (sem triângulo, ou com coordenada inválida), fica o cálculo, com aviso.
- **`paredes_a_conferir`** traz o GlobalId, o motivo e a diferença em mm: base, topo ou espessura diferente da malha,
  comprimento que a repartição do canto não explica, parede sem malha para conferir, ou parede que a exportação já desenhou
  pela malha. A regra está no topo de `malha_salva.rs`. O que ela valia nos 11 pares, com todas ainda calculadas:

  | Motivos | Precisão | Cobertura | Precisão, sem repetir a parede | Cobertura, sem repetir a parede |
  |---|---:|---:|---:|---:|
  | A malha contradiz o cálculo (altura, espessura ou comprimento) | 83% (87 de 105) | 61% (87 de 142) | 89% (47 de 53) | 54% (47 de 87) |
  | A lista inteira | 41% (96 de 232) | 68% (96 de 142) | 44% (55 de 125) | 63% (55 de 87) |

  "Sem repetir" conta uma vez só a parede (mesmo GlobalId) que está em várias versões do mesmo prédio. **Estar fora da lista
  não é garantia:** 46 das 142 erradas foram comparadas e passaram.
- **Anos:** a biblioteca lê a malha de 2015 a 2027. Nos outros anos os três modos dão o mesmo modelo, e no padrão toda
  parede calculada sai "sem malha para conferir". **Só o 2024 foi comparado com o IFC do Revit**; nos outros o relatório
  traz um aviso de "não medido".
- **Algumas paredes já saem da exportação em malha**, em qualquer modo. Elas estão em `paredes_da_malha`, com o
  **comprimento a conferir**: uma sozinha não serve para orçar nem para cortar. As outras estão em `paredes_calculadas`.
  `paredes_com_malha_divergente` lista as da malha em que base, topo ou espessura diferem do cálculo em mais de 5 mm (a
  malha pode estar desatualizada).
- **Vãos.** A malha já vem com o furo, então o corte (`IfcRelVoidsElement`) das paredes da malha sai do IFC. O vão e a
  ligação dele com a porta (`IfcRelFillsElement`) ficam, e o vínculo parede, vão e porta está em `vinculos_de_vaos`. Quem lê
  só o IFC não chega da porta a essas paredes. A parede calculada continua com o corte normal.
- **Falha no meio**, ou fluxo que não seja lido inteiro (limite de tamanho ou arquivo cortado) só na segunda passada: o projeto não se perde, e as paredes
  ficam como a exportação as deixou. No padrão é um aviso, e todas entram em `paredes_a_conferir`; com
  `PelaMalha` é também um sinal em `incompleto`. Tempo esgotado continua sendo erro, e fluxo acima do limite na exportação
  também.
- **Panic ao medir uma parede** na conferência: só ela fica sem conferência, com aviso no relatório.
- **Limite declarado:** se a biblioteca gastar o orçamento de trabalho dela dentro da segunda passada, isso não aparece no
  diagnóstico. A parede afetada sai como parede sem malha.

Nas paredes desenhadas pela malha, com `PelaMalha` ou por serem contraditas:

- **Quem não recebe malha fica exatamente como era.** Ficam de fora a parede sem malha inteira e as peças que dividem o
  mesmo ElementId (pedaços da mesma parede, patamar copiado nos andares de uma escada).
- **Quantidades (`Qto_WallBaseQuantities`) e materiais** são os da exportação; a segunda passada não mexe neles:
  - `Length` vem da curva da parede, não da malha, e só sai quando a biblioteca tem certeza dele: falta na maioria;
  - `Height` é a altura do corpo calculado, que a biblioteca tira quando a malha mede outra. Na malha que ela não consegue medir, a altura
    fica, diferente da malha. Nas 161 paredes contraditas dos arquivos medidos com a 0.31.0, só 50 trazem `Height`, e entre as
    que puderam ser comparadas aconteceu em 1, com 864 mm de diferença. As 18 em `IfcMappedItem` não foram comparadas;
  - `Width` é a espessura do tipo da parede, e nunca muda: na parede contradita pela espessura, difere da malha. Não foi
    comparado. `GrossVolume` depende dele;
  - `NetVolume` é o da malha, quando ela é fechada, de faces planas e de uma peça só. Sem isso a biblioteca só o escreve em
    parede reta sem nenhum corte, pela caixa, o que não apareceu nos projetos medidos.

  Contado com a 0.29.0 nos 7 pares grandes, nas 3.229 paredes da malha: `NetVolume` em 3.047, nenhum diferente da malha (a maior diferença é
  de 0,005%); `Length` em 303, um diferente (18 mm, os outros a menos de 0,01 mm); `Height` em 2.354, nenhum diferente. As 105
  paredes de malha aberta ou em pedaços saíram sem `NetVolume`.

## Caixas no lugar da forma

Todo elemento que a `rvt` desenha como caixa (reta, girada ou inclinada) está em `aproximados`, com a fonte. Guarda-corpo e
terreno que só teriam a caixa do registro saem **sem forma** desde a 0.31.0, com sinal em `incompleto`.

A família cujo desenho salvo é vazio sai do IFC. É contada em `sem_desenho_proprio`, com um aviso que não é sinal de falta.

## Limites (padrão de `Opcoes`)

| Limite | Valor |
|---|---|
| Tamanho do arquivo | 500 MiB |
| Conteúdo de cada fluxo, descomprimido | 256 MiB |
| IFC gerado | 1 GiB |
| Tempo da leitura, depois que o arquivo está na memória | 180 s |
| Leituras ao mesmo tempo no processo | 1 |

Versões: a `rvt` declara `partial` para 2023, 2024 e 2025 (`Confianca::Parcial`) e `experimental` para as outras que lê
(`Confianca::Experimental`). Antes de 2008, ou sem status declarado, a versão não é lida.

Não protegido: falta de memória e estouro de pilha abortam o processo; a `rvt` não tem teto de memória total; o
cancelamento do tempo esgotado é cooperativo (a thread pode seguir até o próximo ponto de consulta).

## Testes sem arquivos reais

```
cargo test -p leitor_rvt --locked
```

As duas amostras sintéticas de `tests/dados/` (do rvt-rs, só o contêiner, sem elementos; ver `tests/dados/ORIGEM.md`)
abrem e têm o ano certo. Os arquivos estragados (`tests/estragados.rs`) rodam 1500 casos por amostra com semente fixa;
`LEITOR_RVT_CASOS` troca o número.

## Testes com arquivos reais

Projetos de pessoas e de parceiros nunca entram no repositório. Os testes acham a pasta pela variável `LEITOR_RVT_REAIS`:

```
LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --locked --test reais --test reais_estragados -- --ignored --nocapture
```

Em `reais` e `malha_salva_reais`, cada arquivo roda num **processo filho** (o próprio binário de teste, chamado de novo), um de
cada vez: no mesmo processo, o pico de um arquivo carregaria a memória retida do anterior. O teste reprova se um filho falhar,
não rodar até o fim ou não medir o tempo e o pico. O pico só é medido no Linux, então fora dele os dois reprovam. Para ver a
saída inteira de um arquivo, rode o teste com `LEITOR_RVT_FILHO` no número dele; ela pode trazer nomes.

- `reais`: cada `.rvt` direto na pasta (sem subpastas) tem que abrir em menos de 180 s, com pico de memória da leitura
  abaixo de 2 GB, e o IFC gerado tem que abrir no `leitor_ifc` com geometria. Imprime os sinais de `incompleto` (sem
  nome de arquivo) e as aberturas que o `leitor_ifc` não gera. Também tem um teste de tempo esgotado: o maior `.rvt`
  com 1 s de tempo máximo tem que dar `TempoEsgotado`, e a conta de leituras tem que voltar a zero em menos de 180 s
  (os dois testes do binário rodam um de cada vez).
- `reais_estragados`: 40 casos estragados (`LEITOR_RVT_CASOS`) sobre o menor `.rvt` da pasta em que a segunda passada rodou e
  pôs parede em malha, cada um lido no padrão e com `PelaMalha`. Só informa quantas leituras abertas têm menos elementos que o original e nenhum sinal de `incompleto`.
- `malha_salva_reais`: lê cada `.rvt` nos três modos e compara os IFC com o de `SoCalculada`. Com `PelaMalha` só podem mudar
  as paredes da malha e as lajes calculadas como patamar; no padrão, só as paredes contraditas na altura ou na espessura. Nenhum
  vínculo de vão pode se perder, fora de 2015 a 2027 nada pode mudar, e nos três modos todo pavimento tem que estar na altura
  dele. O pico da segunda e da terceira leitura do filho inclui o que sobrou da primeira. Roda à parte:

```
LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --locked --test malha_salva_reais -- --ignored --nocapture
```

Sem a variável, os três testes avisam que NÃO rodaram. A saída traz só números ("arquivo 1", "arquivo 2"), nunca nomes.

## Exemplo: comparar

Compara um IFC de teste com o IFC de referência exportado pelo Revit do mesmo arquivo. O teste pode ser um IFC tirado do
`.rvt` ou o próprio `.rvt`:

```
cargo run -p leitor_rvt --example comparar -- <teste.ifc|teste.rvt> <referencia.ifc> [aproximados.txt] [--formato texto|json] [--paredes conferida|malha|calculada]
```

- As **paredes** são aprovadas pela medida "mesmo espaço" (`src/mesmo_espaco.rs`): base e topo dentro de 5 mm, e nenhuma falta
  ou sobra de mais de 10 mm que outra parede não cubra. Reprova o arquivo com menos de 95% das paredes assim; parede a mais
  conta como erro. A medida antiga, parede por parede, continua na saída como informação. As outras classes não mudaram.
- Com `.rvt` no primeiro argumento (sem diferenciar maiúsculas), o arquivo é lido pelo `leitor_rvt` e o IFC gerado é o teste.
  A lista de aproximados vem do relatório da leitura (só os que têm GlobalId), então `aproximados.txt` não é aceito junto
  com `.rvt`.
- `--paredes` escolhe o modo das paredes do `.rvt`; sem ele vale o padrão, `conferida`. Nesse modo a saída lista as paredes a
  conferir e diz, por grupo de motivos, quantas das erradas a lista aponta, e quantas certas ela aponta à toa (objeto `conferencia` do JSON).
- O topo da saída (texto) e o objeto `leitura_rvt` (JSON) trazem o ano, a confiança que a `rvt` declara, elementos, com
  forma, níveis, aproximados, fontes por `BodySource` e o tempo da leitura. Com `.ifc`, `leitura_rvt` é `null` no JSON.

Código de saída: 0 aprovado, 1 reprovado, 2 erro de uso, de leitura ou de comparação. Erro do `leitor_rvt` sai com 2 e o
texto do erro, sem o nome do arquivo. Os nomes dos arquivos não entram na saída.

## Licenças

`rvt`: Apache-2.0. As amostras de `tests/dados/` são do rvt-rs (Apache-2.0); as cópias de `LICENSE` e `NOTICE` estão na
mesma pasta, byte a byte.

## Documentos das provas

- Versão 0.31.0 e o padrão novo das paredes, com os números atuais: [docs/leitor-rvt-resultado-v031.md](../../docs/leitor-rvt-resultado-v031.md)
- Paredes pela malha salva (R0b): [docs/leitor-rvt-resultado-r0b.md](../../docs/leitor-rvt-resultado-r0b.md)
- Resultado da prova R0, com as tabelas por par e os critérios: [docs/leitor-rvt-resultado-r0.md](../../docs/leitor-rvt-resultado-r0.md)
- Licenças das dependências novas e pontos para o parecer: [docs/leitor-rvt-licencas.md](../../docs/leitor-rvt-licencas.md)
