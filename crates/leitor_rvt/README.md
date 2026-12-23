# leitor_rvt

Leitura de projetos do Revit (`.rvt`), só leitura. Abre o arquivo com a biblioteca `rvt` (Apache-2.0, fixada em `=0.29.0`),
dentro de limites de tamanho, memória e tempo, e entrega o projeto como IFC4 em memória, que o `leitor_ifc` lê.

## O que é

- Uma **prova**: mede o que a `rvt` lê de verdade em projetos reais, antes de qualquer tela ou de qualquer conversão.
- Uma leitura protegida: arquivo que não é Revit, versão não lida, panic da biblioteca, tempo esgotado e tamanho
  acima do limite viram erro com mensagem em português.
- Faltas que a biblioteca informa (orçamento de trabalho, limite de varredura, gráficos salvos, tabela de elementos,
  pavimentos, áreas, fases ou escadas de vários pavimentos não lidos, registros de
  elemento sem dono declarado) não viram erro: entram em `incompleto`, em português, e a leitura segue `Ok`. Parada que
  a biblioteca não informa não aparece em lugar nenhum.

## O que não é

- **Prova; o programa não usa.** Nenhum outro pacote depende deste, e o `app` não o liga.
- Não grava RVT, não lê famílias `.rfa`, não lê parâmetros com nome e não lê instalações (MEP).
- Não mede fidelidade por conta própria: a confiança de cada versão é o que a matriz da `rvt` declara, não uma medição daqui.

## Paredes pela malha salva

A `rvt` calcula o contorno da parede pelo eixo e pelas regras de encontro, e às vezes erra o canto. O arquivo também guarda
a malha 3D que o Revit desenhou por último. Depois da exportação, uma segunda passada troca o corpo das paredes e das
lajes de patamar de escada por essa malha (`src/malha_salva.rs`). Ligada por padrão; `Opcoes::paredes_pela_malha = false`
desliga e devolve o contorno calculado, para comparar.

- **Anos:** só onde a biblioteca lê a malha, de 2023 a 2027. Nos outros nada muda. **Só o 2024 foi comparado com o IFC do
  Revit**; em 2023 e de 2025 a 2027 o relatório traz um aviso de "não medido".
- **Quem não recebe malha fica exatamente como era.** Ficam de fora a parede sem malha inteira e as peças que dividem o
  mesmo ElementId (pedaços da mesma parede, patamar copiado nos andares de uma escada).
- **Nem toda parede fica no espaço certo.** Nos 11 projetos de 2024 comparados com o IFC do Revit, cerca de 5% das paredes
  não ocupam o mesmo espaço (até 9,5% num projeto). O relatório da leitura não sabe dizer quais.
- **Comprimento a conferir.** A malha divide os cantos de outro jeito que o IFC do Revit: mesmo no espaço certo, uma parede
  sozinha não serve para orçar nem para cortar. A lista está em `paredes_da_malha`; as outras paredes, em
  `paredes_calculadas`.
- **Malha que pode estar desatualizada.** `paredes_com_malha_divergente` lista aquelas em que base, topo ou espessura
  diferem do cálculo em mais de 5 mm.
- **Vãos.** A malha já vem com o furo, então o corte (`IfcRelVoidsElement`) dessas paredes sai do IFC. O vão e a ligação
  dele com a porta (`IfcRelFillsElement`) ficam, e o vínculo parede, vão e porta está em `vinculos_de_vaos`. Quem lê só o
  IFC não chega da porta à parede. A parede calculada continua com o corte normal.
- **Falha no meio**, ou fluxo que passe do limite de tamanho só na segunda passada: o projeto não se perde. As paredes ficam
  como a exportação as deixou, com um sinal em `incompleto`. A exportação já põe em malha algumas paredes, e o corte dos vãos
  delas sai do IFC do mesmo jeito. Tempo esgotado continua sendo erro, e fluxo acima do limite na exportação também.
- **Limite declarado:** se a biblioteca gastar o orçamento de trabalho dela dentro da segunda passada, isso não aparece no
  diagnóstico. A parede afetada fica com o contorno calculado e entra em `paredes_calculadas`.
- **Quantidades (`Qto_WallBaseQuantities`) e materiais** são os da exportação; a segunda passada não mexe neles:
  - `Length` vem da curva da parede, não da malha, e só sai quando a biblioteca tem certeza dele: falta na maioria;
  - `Height` é a altura do corpo calculado, que a biblioteca tira quando a malha mede outra;
  - `NetVolume` é o da malha, quando ela é fechada, de faces planas e de uma peça só. Sem isso a biblioteca só o escreve em
    parede reta sem nenhum corte, pela caixa, o que não apareceu nos projetos medidos.

  Contado nos 7 pares grandes, nas 3.229 paredes da malha: `NetVolume` em 3.047, nenhum diferente da malha (a maior diferença é
  de 0,005%); `Length` em 303, um diferente (18 mm, os outros a menos de 0,01 mm); `Height` em 2.354, nenhum diferente. As 105
  paredes de malha aberta ou em pedaços saíram sem `NetVolume`.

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
  pôs parede em malha. Só informa quantos casos abertos têm menos elementos que o original e nenhum sinal de `incompleto`.
- `malha_salva_reais`: lê cada `.rvt` com e sem a malha e compara os dois IFC. Só podem mudar as paredes da malha e as
  lajes calculadas como patamar, nenhum vínculo de vão pode se perder, e fora de 2023 a 2027 nada pode mudar. O pico da leitura
  sem a malha, a segunda do filho, inclui o que sobrou da primeira. Roda à parte:

```
LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --locked --test malha_salva_reais -- --ignored --nocapture
```

Sem a variável, os três testes avisam que NÃO rodaram. A saída traz só números ("arquivo 1", "arquivo 2"), nunca nomes.

## Exemplo: comparar

Compara um IFC de teste com o IFC de referência exportado pelo Revit do mesmo arquivo. O teste pode ser um IFC tirado do
`.rvt` ou o próprio `.rvt`:

```
cargo run -p leitor_rvt --example comparar -- <teste.ifc|teste.rvt> <referencia.ifc> [aproximados.txt] [--formato texto|json]
```

- As **paredes** são aprovadas pela medida "mesmo espaço" (`src/mesmo_espaco.rs`): base e topo dentro de 5 mm, e nenhuma falta
  ou sobra de mais de 10 mm que outra parede não cubra. Reprova o arquivo com menos de 95% das paredes assim; parede a mais
  conta como erro. A medida antiga, parede por parede, continua na saída como informação. As outras classes não mudaram.
- Com `.rvt` no primeiro argumento (sem diferenciar maiúsculas), o arquivo é lido pelo `leitor_rvt` e o IFC gerado é o teste.
  A lista de aproximados vem do relatório da leitura (só os que têm GlobalId), então `aproximados.txt` não é aceito junto
  com `.rvt`.
- O topo da saída (texto) e o objeto `leitura_rvt` (JSON) trazem o ano, a confiança que a `rvt` declara, elementos, com
  forma, níveis, aproximados, fontes por `BodySource` e o tempo da leitura. Com `.ifc`, `leitura_rvt` é `null` no JSON.

Código de saída: 0 aprovado, 1 reprovado, 2 erro de uso, de leitura ou de comparação. Erro do `leitor_rvt` sai com 2 e o
texto do erro, sem o nome do arquivo. Os nomes dos arquivos não entram na saída.

## Licenças

`rvt`: Apache-2.0. As amostras de `tests/dados/` são do rvt-rs (Apache-2.0); as cópias de `LICENSE` e `NOTICE` estão na
mesma pasta, byte a byte.

## Documentos das provas

- Paredes pela malha salva (R0b), com os números atuais: [docs/leitor-rvt-resultado-r0b.md](../../docs/leitor-rvt-resultado-r0b.md)
- Resultado da prova R0, com as tabelas por par e os critérios: [docs/leitor-rvt-resultado-r0.md](../../docs/leitor-rvt-resultado-r0.md)
- Licenças das dependências novas e pontos para o parecer: [docs/leitor-rvt-licencas.md](../../docs/leitor-rvt-licencas.md)
