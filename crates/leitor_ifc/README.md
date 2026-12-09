# leitor_ifc

Leitura protegida de arquivos IFC (STEP `.ifc`, `.ifczip` e a detecção de IFC5 em JSON, que é recusado) para o
programa. Usa a [ifc-lite](https://github.com/LTplus-AG/ifc-lite) 33.0.0 (MPL-2.0) por baixo, fixada com `=33.0.0`.

Esta é a etapa 0: só lê e mede. Não altera o modelo, o app nem a tela. Relatório completo em
`docs/leitor-ifc-etapa0.md`; licenças em `docs/leitor-ifc-licencas.md`.

## Uso

```rust
use leitor_ifc::{ler_arquivo, Opcoes};

let leitura = ler_arquivo("modelo.ifc", &Opcoes::default())?;
println!("{} elementos", leitura.relatorio.elementos_construcao);
```

- `ler_arquivo(caminho, &Opcoes)` e `ler_bytes(bytes, &Opcoes)` devolvem `Leitura { texto, relatorio, malhas }`.
- `Opcoes::default()` põe os limites (tempo, entidades, profundidade, triângulos, razão de compressão, memória) e deixa a
  geometria desligada. Ligue com `gerar_geometria = true`. Com a geometria ligada, as aberturas (vazios) são aplicadas por
  padrão (`aplicar_vazios = true`); `aplicar_vazios = false` (ou `--sem-vazios` no relatório) desliga, com menos triângulos
  e menos tempo. O teto total de triângulos é de 10 milhões (840 MB de saída).
- Os erros são `Erro`, com mensagens em português. Os limites atingidos viram `Erro::LimiteExcedido` com o tipo
  (`Limite::Entidades`, `ProfundidadeReferencias`, `TriangulosPorObjeto`, `MemoriaPorObjeto`, `TriangulosTotal`,
  `TamanhoDescompactado`). `MemoriaPorObjeto` é a recusa de um elemento cuja montagem passa do teto de memória da sua conta
  de recursos (252 bytes por triângulo de conta).
- A leitura roda numa thread própria. Quem chama espera no máximo `tempo_maximo`; depois recebe `TempoEsgotado`, o
  cancelamento vai para a thread (inclusive para a montagem do elemento que está em curso) e a vaga só volta quando ela
  termina. Com `leituras_simultaneas_maximas` leituras ainda em andamento, a nova chamada dá `Ocupado`.

## Exemplo de relatório

```
cargo run --release -p leitor_ifc --example relatorio -- --geometria --formato markdown <arquivo ou pasta>...
```

Lê os arquivos (pastas não são percorridas recursivamente) e mostra esquema, aplicativo, entidades, elementos, falhas,
triângulos e tempos. `--formato json` e `--com-nomes` também existem.

## Testes

```
cargo test -p leitor_ifc
RUST_MIN_STACK=524288 cargo test -p leitor_ifc --lib --tests
```

Testes que precisam de arquivos grandes ou demorados ficam `#[ignore]`:

- `corpus_completo`: lê o corpus grande. Precisa de `LEITOR_IFC_CORPUS` com as pastas (separadas por `:`), e cada pasta tem
  de ter os arquivos diretamente dentro (não lê subpastas). Baixe os arquivos com `ferramentas/baixar-corpus.sh` (ou `.ps1`),
  que confere o sha256 de cada um.
- `fuzz_100_mil`: 100 mil casos de arquivos estragados, semente fixa. Reprova em panic e em tempo esgotado.
- `arquivo_grande`: gera um IFC de ~235 MB em `temp` e mede tempo e pico de memória.
- `reais`: lê a pasta indicada em `LEITOR_IFC_REAIS` (ex.: `/mnt/project-files/leitor-ifc/reais/`, que ainda não existe).
  Sem a variável, passa sem ler nada.

O corpus pequeno versionado fica em `tests/dados/publico/`, com a atribuição em `ATRIBUICAO.md` (CC BY 4.0). No `.gitattributes`
da raiz, esses arquivos têm `-text`, para o git não converter as quebras de linha.

Os testes dos limites de memória por objeto, do teto total e do cancelamento na montagem rodam no `cargo test` normal. O do
caminho paralelo do rayon (`tests/paralelo.rs`) é só para Linux, porque conta as threads do processo em `/proc`.
