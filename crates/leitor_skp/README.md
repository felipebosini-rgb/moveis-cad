# leitor_skp

Leitor de arquivos .skp (modelos 3D de programa de modelagem) **somente leitura**, **etapa 0**: abre o arquivo com a biblioteca OpenSKP, com limites, tempo máximo, cancelamento e proteção contra panic, mede o que ela entrega e leva o modelo ao importador de modelos 3D pelo GLB. A conversão direta para o modelo do programa é a etapa 1.

## Biblioteca e licença

- **OpenSKP 1.8.0**, de Ahsan Mehmood, licença **MIT** (`third_party/openskp/LICENSE`), Rust puro e sem dependências. Cópia **fixa** em `third_party/openskp`, origem e commit em `third_party/openskp/VENDORED.md`. O `src/` não é editado; correção nossa vai neste pacote.
- **Aviso:** a OpenSKP é **engenharia reversa do formato .skp feita por terceiro**, sem afiliação com o fabricante do formato. Antes de vender o programa com este leitor ligado, é preciso **parecer jurídico**. Detalhes em [docs/leitor-skp-licencas.md](../../docs/leitor-skp-licencas.md).

## O que o pacote entrega

- `ler_bytes` / `ler_arquivo`: lê o .skp e devolve a `Leitura` (a cena da OpenSKP, com instâncias preservadas, e o `Relatorio`).
- `ler_como_cena` / `ler_arquivo_como_cena`: a mesma leitura, mais a conversão para o GLB e a cena do `importador`, tudo dentro dos mesmos limites.
- `Opcoes`: limites e escolhas (tamanho do arquivo, tempo, cancelamento, limites de saída, bytes descomprimidos). O `Default` traz os valores do produto.
- `leituras_em_andamento()`: leituras ativas no processo, incluindo as que foram abandonadas e ainda não terminaram.
- `Erro` com mensagens em português, para a tela. O detalhe técnico fica em `detalhe_tecnico()`, para o log.

## Como a leitura é protegida

1. **Antes de ler:** tamanho do arquivo (`tamanho_maximo_arquivo`, 200 MB). Cabeçalho `FF FE FF 0E`.
2. **Bomba de descompressão:** num VFF, a soma dos tamanhos **declarados** das entradas do ZIP interno tem de caber em `bytes_descomprimidos_maximos` (1 GB, provisório). Isso acontece **antes** da thread e antes de a OpenSKP descomprimir qualquer coisa.
3. **Thread própria**, com pilha de `tamanho_pilha` e `catch_unwind`: panic vira `FalhaInterna`, o processo segue.
4. **Tempo e cancelamento:** quem chama espera em fatias de 25 ms. Passado `tempo_maximo` (ou com o `cancelamento` ligado), devolve `TempoEsgotado` ou `Cancelado`, e a thread para no próximo ponto de consulta. `Duration::MAX` quer dizer sem prazo.
5. **Limite de instâncias durante a montagem:** a OpenSKP relata progresso a cada 500 instâncias, e o pacote interrompe a leitura ao passar de `instancias_maximas` (`LimiteDuranteLeitura`).
6. **Limites de saída** depois da leitura: triângulos, instâncias, definições, texturas e bytes de textura (`LimiteExcedido`).
7. **Conversão:** o GLB e o importador rodam na mesma thread, com pontos de consulta de cancelamento antes de cada um. Dentro do GLB e do importador não há ponto de consulta.

Os detalhes e os números estão em [docs/leitor-skp-achados.md](../../docs/leitor-skp-achados.md).

## Erros para o usuário

| Erro | Quando |
|---|---|
| `NaoAbriu`, `NaoEArquivo`, `ArquivoMudou` | disco |
| `Ocupado` | leitura anterior, abandonada, ainda terminando |
| `ArquivoGrande` | passa de `tamanho_maximo_arquivo` |
| `ArquivoInvalido` | não é um .skp que a OpenSKP abre |
| `EstruturaRecusada` | a OpenSKP recusou por aninhamento, instâncias ou bloco ZIP anormal |
| `TempoEsgotado`, `Cancelado` | prazo ou cancelamento |
| `LimiteExcedido` | passou de um limite de saída (contagem exata, ou bytes descomprimidos antes de ler) |
| `LimiteDuranteLeitura` | a montagem passou de `instancias_maximas` e foi interrompida (contagem mínima) |
| `FalhaInterna` | panic capturado |
| `Conversao`, `Importador` | o GLB ou o importador não aceitou o modelo (o texto técnico fica no log) |

## Como rodar os testes

```
cargo test -p leitor_skp
cargo clippy -p leitor_skp --all-targets -- -D warnings
cargo fmt -p leitor_skp -- --check
```

A bateria padrão não precisa de arquivo nenhum: usa .skp gerados pelo próprio escritor da OpenSKP (inclusive uma cadeia de componentes, para o prazo e o limite de instâncias, e uma bomba de descompressão montada em memória). A fuzz tem semente fixa (`LEITOR_SKP_CASOS` muda a quantidade). Os testes que olham o contador global de leituras ficam em `tests/cancelamento.rs` e `tests/ocupado.rs`, cada um com seu binário ou seu mutex.

Com os fixtures da OpenSKP (194 arquivos, fora do repositório), rodar em release, que é o caminho do relatório:

```
OPENSKP_FIXTURES=/tmp/openskp-fixtures LEITOR_SKP_RELATORIO=<arquivo.md> \
  cargo test --release -p leitor_skp --test fixtures -- --nocapture
```

Com arquivos reais (nunca entram no repositório; a saída é anônima, sem nomes nem conteúdo):

```
LEITOR_SKP_REAIS=<pasta> LEITOR_SKP_RELATORIO=<arquivo.md> \
  cargo test --release -p leitor_skp --test reais -- --nocapture
```

Com `LEITOR_SKP_REAIS` definida, uma pasta **sem arquivos .skp reprova** a bateria: a variável foi pedida de propósito. Sem a variável, a bateria pula.

## Regra: arquivos reais nunca entram no repositório

Arquivos .skp de clientes ou de usuários **nunca** são copiados para o repositório, nem os nomes, nem o conteúdo (camadas, textos, medidas) em código, testes ou documentos. Os testes reais leem direto da pasta indicada, e os relatórios mostram só números e categorias de erro. O `.gitignore` da raiz também barra `*.skp`.

## Marca

Escrevemos só que o programa **abre arquivos .skp**. Não usamos marcas, logotipos nem termos de compatibilidade de produtos de terceiros nos textos ao usuário.
