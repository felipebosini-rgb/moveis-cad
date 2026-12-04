# leitor_dwg

Pacote da **etapa 0** da leitura de arquivos .dwg no programa.

## O que é a etapa 0

Antes de depender da biblioteca [acadrust](https://crates.io/crates/acadrust) (versão fixa 0.6.9, licença MPL-2.0) para abrir arquivos .dwg, fazemos um **teste de aprovação**: embrulhamos a biblioteca com proteções e medimos o que ela entrega em arquivos de verdade. Esta etapa **não converte nada para os tipos do nosso programa**; só abre, conta e relata. Se a acadrust falhar, a falha é registrada (arquivo, linha, como reproduzir) e relatada, sem esconder nem ignorar teste. A biblioteca em si não é modificada.

## O que o pacote faz

O programa abre arquivos .dwg por uma leitura protegida:

- o **arquivo inteiro é lido para a memória** (nunca se usa mmap);
- a leitura roda em **thread separada**, com **proteção contra panic**: se a biblioteca travar ou quebrar, o programa continua de pé e recebe um erro em português;
- **limites padrão**: arquivo de até 500 MB, 2 GB no total descomprimido, 30 segundos por arquivo e 2 milhões de entidades;
- **modo tolerante** (failsafe) ligado: o que der para ler é aproveitado, e os avisos viram parte do relatório.

O código fica em `src/` (`opcoes.rs`, `erro.rs`, `versao.rs`, `relatorio.rs` e a leitura em `lib.rs`).

## Como rodar os testes

Testes normais (não precisam de arquivo nenhum):

```
cargo test -p leitor_dwg
```

Testes com arquivos reais (ficam ignorados por padrão; você aponta a pasta):

```
LEITOR_DWG_REAIS=<pasta> cargo test -p leitor_dwg --release --test reais -- --ignored --nocapture
```

Relatório de uma pasta de arquivos:

```
cargo run -p leitor_dwg --release --example relatorio -- <pasta>
```

Não rode `cargo test --workspace` (é pesado por causa do Slint e do wgpu); use sempre `-p leitor_dwg`. Antes de enviar mudanças: `cargo clippy -p leitor_dwg --all-targets -- -D warnings` e `cargo fmt --all`.

## Regra: arquivos reais nunca entram no repositório

Arquivos .dwg ou .dxf de clientes ou de usuários **nunca** são copiados para o repositório, nem os nomes deles, nem o conteúdo (camadas, textos, medidas) em código, testes ou documentos. Os testes reais leem direto da pasta indicada em `LEITOR_DWG_REAIS`, e os relatórios mostram só números e códigos de erro. Os testes automáticos usam arquivos gerados por nós.

## Marca

Escrevemos só que o programa **abre arquivos .dwg**. Não usamos termos de compatibilidade com produtos de terceiros, logotipos ou selos.

## Mais informações

- Licenças das dependências e pontos para o parecer jurídico: [docs/leitor-dwg-licencas.md](../../docs/leitor-dwg-licencas.md)
- DWG de referência para teste, gerados no AutoCAD 2020: [ferramentas/autocad/README.md](ferramentas/autocad/README.md)
