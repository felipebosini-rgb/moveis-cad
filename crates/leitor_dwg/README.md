# leitor_dwg

Pacote da leitura de arquivos .dwg no programa: **etapa 0** (leitura protegida e teste de aprovação da `acadrust`) e **etapa 1** (conversão para o documento do CAD 2D, [docs/leitor-dwg-conversao.md](../../docs/leitor-dwg-conversao.md)).

## Etapa 1: o que o pacote entrega agora

`ler_desenho_arquivo` e `ler_desenho_bytes` abrem o DWG pela leitura protegida da etapa 0 e já entregam um `modelo::Documento2D` (o mesmo que o leitor de DXF do `cad2d` entrega), mais os avisos em português do que não foi convertido. `converter` faz só a conversão de um `CadDocument`. O que converte, o que não converte e as diferenças conhecidas estão em `docs/leitor-dwg-conversao.md`. Os testes comparam a conversão com o leitor de DXF (`tests/conversao_oraculo.rs`).

## Etapa 0: leitura protegida

## O que é a etapa 0

Antes de depender da biblioteca [acadrust](https://crates.io/crates/acadrust) (versão fixa 0.6.9, licença MPL-2.0) para abrir arquivos .dwg, fazemos um **teste de aprovação**: embrulhamos a biblioteca com proteções e medimos o que ela entrega em arquivos de verdade. Esta etapa **não converte nada para os tipos do nosso programa** (a conversão é a etapa 1); só abre, conta e relata. Se a acadrust falhar, a falha é registrada (arquivo, linha, como reproduzir) e relatada, sem esconder nem ignorar teste. A biblioteca em si não é modificada.

## O que o pacote faz

O programa abre arquivos .dwg por uma leitura protegida:

- o **arquivo inteiro é lido para a memória** (nunca se usa mmap);
- a leitura roda em **thread separada**, com **proteção contra panic** e **tempo máximo**: se a biblioteca der panic ou demorar demais, o programa continua de pé e recebe um erro em português. Isso **não cobre falta de memória nem estouro de pilha**, que derrubam o processo inteiro (o `catch_unwind` não os pega). A thread de uma leitura abandonada por tempo esgotado continua viva até a biblioteca consultar o cancelamento (um arquivo estragado de 62 KB chegou a 1,78 GB de memória, achado 1); por isso um contador global recusa nova leitura com `Erro::Ocupado` enquanto houver uma ativa (`leituras_em_andamento()`);
- o disco é lido na thread de quem chama e **não entra no tempo máximo**; pasta, FIFO e arquivo que muda durante a leitura são recusados;
- **limites padrão**: arquivo de até 500 MB, 2 GB no total descomprimido, 30 segundos por arquivo e 2 milhões de entidades;
- **modo tolerante** (failsafe) ligado: o que der para ler é aproveitado, e os avisos viram parte do relatório.

O código fica em `src/` (`opcoes.rs`, `erro.rs`, `versao.rs`, `relatorio.rs` e a leitura em `lib.rs`); a conversão fica em `src/conversao/`.

## Como rodar os testes

Testes normais (não precisam de arquivo nenhum):

```
cargo test -p leitor_dwg
```

Os arquivos estragados (`tests/estragados.rs`) usam semente fixa, para repetir sempre os mesmos casos; `LEITOR_DWG_SEMENTE=aleatoria` sorteia outra (impressa no resumo, com `-- --nocapture`), `LEITOR_DWG_CASOS` muda a quantidade e `LEITOR_DWG_TEMPO` o tempo por arquivo, em segundos.

Testes com arquivos reais (ficam ignorados por padrão; você aponta a pasta):

```
LEITOR_DWG_REAIS=<pasta> cargo test -p leitor_dwg --release --test reais -- --ignored --nocapture
```

Relatório de uma pasta de arquivos (a saída é anônima: sem nomes, textos nem coordenadas; os erros saem só como categoria fixa):

```
cargo run -p leitor_dwg --release --example relatorio -- <pasta> [--ida-e-volta]
```

O CI roda este pacote num job próprio (`leitor_dwg`), e o `cargo test --workspace` dos outros jobs o exclui (`--exclude leitor_dwg`). Localmente, não rode `cargo test --workspace` (é pesado por causa do Slint e do wgpu); use `-p leitor_dwg`. Antes de enviar mudanças: `cargo clippy -p leitor_dwg --all-targets -- -D warnings` e `cargo fmt --all`.

## Regra: arquivos reais nunca entram no repositório

Arquivos .dwg ou .dxf de clientes ou de usuários **nunca** são copiados para o repositório, nem os nomes deles, nem o conteúdo (camadas, textos, medidas) em código, testes ou documentos. Os testes reais leem direto da pasta indicada em `LEITOR_DWG_REAIS`, e os relatórios mostram só números e códigos de erro. Os testes automáticos usam arquivos gerados por nós.

## Marca

Escrevemos só que o programa **abre arquivos .dwg**. Não usamos termos de compatibilidade com produtos de terceiros, logotipos ou selos.

## Mais informações

- Licenças das dependências e pontos para o parecer jurídico: [docs/leitor-dwg-licencas.md](../../docs/leitor-dwg-licencas.md)
- DWG de referência para teste, gerados no AutoCAD 2020: [ferramentas/autocad/README.md](ferramentas/autocad/README.md)
