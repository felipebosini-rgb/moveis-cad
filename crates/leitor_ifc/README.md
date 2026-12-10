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
- `Opcoes::default()` põe os limites (tempo, entidades, profundidade, triângulos e memória por objeto, bytes das malhas do
  modelo, razão de compressão, aviso de memória) e deixa a geometria desligada. Ligue com `gerar_geometria = true`.
  Com a geometria ligada, as aberturas (vazios) são aplicadas por padrão (`aplicar_vazios = true`); `aplicar_vazios = false`
  (ou `--sem-vazios` no relatório) desliga, com menos triângulos e menos tempo. Com vazios ligados, os `IfcOpeningElement`
  não viram malha, e um elemento com mais de 256 aberturas (`aberturas_maximas_por_hospedeiro`) sai da malha sem os vazios,
  com aviso.
- Por objeto (elemento de construção): até 2 milhões de triângulos, memória de saída de 252 bytes por triângulo e 8 GiB de
  trabalho (cópias da montagem). O objeto que passa de um desses tetos **não entra na malha**: vira falha dele no
  relatório (tipo, GlobalId e motivo), e o arquivo segue. O teto total das malhas é de 800 MB guardados (posições,
  normais e índices): passou disso, a leitura falha com `LimiteExcedido` (`MemoriaDasMalhas`).
- As posições de `MalhaLida` são `f32` **relativas** a `origem_mm` (`f64`, o centro da caixa do objeto, em mm no sistema
  do projeto). `MalhaLida::ponto_mm(i)` devolve o ponto do mundo em `f64`. A RTC do modelo é pedida à biblioteca, então
  um modelo longe da origem (georreferenciado) não perde precisão no `f32`.
- Os erros são `Erro`, com mensagens em português. Os limites do arquivo viram `Erro::LimiteExcedido` com o tipo
  (`Limite::Entidades`, `ProfundidadeReferencias`, `TamanhoDescompactado`, `MemoriaDasMalhas`). Os de objeto
  (`TriangulosPorObjeto`, `MemoriaPorObjeto`, `TrabalhoPorObjeto`) viram falha do elemento no relatório, não erro do
  arquivo. `MemoriaPorObjeto` é a recusa de um elemento cuja saída de montagem passa do teto de memória da sua conta.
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
- `georreferencia`, teste `esplanades_caixas_com_e_sem_vazios_e_vertices_dentro_da_caixa`: precisa de `LEITOR_IFC_CORPUS`
  com o `Esplanades_AR.ifc`. Os sintéticos deslocados (km) rodam no `cargo test` normal.

O corpus pequeno versionado fica em `tests/dados/publico/`, com a atribuição em `ATRIBUICAO.md` (CC BY 4.0). No `.gitattributes`
da raiz, esses arquivos têm `-text`, para o git não converter as quebras de linha.

Os testes dos limites de memória e de trabalho por objeto, do teto total de bytes, das aberturas por elemento e do
cancelamento na montagem e no recorte rodam no `cargo test` normal. O do caminho paralelo do rayon (`tests/paralelo.rs`) é
só para Linux, porque conta as threads do processo em `/proc`.

Números medidos e o item a item da revisão estão em `docs/leitor-ifc-etapa0.md` (seções 15 e 16).
