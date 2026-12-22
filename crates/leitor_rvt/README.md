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

- `reais`: cada `.rvt` direto na pasta (sem subpastas) tem que abrir em menos de 180 s, com pico de memória da leitura
  abaixo de 2 GB, e o IFC gerado tem que abrir no `leitor_ifc` com geometria. Imprime os sinais de `incompleto` (sem
  nome de arquivo) e as aberturas que o `leitor_ifc` não gera. Também tem um teste de tempo esgotado: o maior `.rvt`
  com 1 s de tempo máximo tem que dar `TempoEsgotado`, e a conta de leituras tem que voltar a zero em menos de 180 s
  (os dois testes do binário rodam um de cada vez).
- `reais_estragados`: 40 casos estragados (`LEITOR_RVT_CASOS`) sobre o menor `.rvt` da pasta. Só informa quantos casos
  abertos têm menos elementos que o original e nenhum sinal de `incompleto`.

Sem a variável, os dois testes avisam que NÃO rodaram. A saída traz só números ("arquivo 1", "arquivo 2"), nunca nomes.

## Exemplo: comparar

Compara um IFC de teste com o IFC de referência exportado pelo Revit do mesmo arquivo. O teste pode ser um IFC tirado do
`.rvt` ou o próprio `.rvt`:

```
cargo run -p leitor_rvt --example comparar -- <teste.ifc|teste.rvt> <referencia.ifc> [aproximados.txt] [--formato texto|json]
```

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

## Documentos da prova R0

- Resultado da prova, com as tabelas por par e os critérios: [docs/leitor-rvt-resultado-r0.md](../../docs/leitor-rvt-resultado-r0.md)
- Licenças das dependências novas e pontos para o parecer: [docs/leitor-rvt-licencas.md](../../docs/leitor-rvt-licencas.md)
