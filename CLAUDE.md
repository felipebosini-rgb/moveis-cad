# Axiordos Arq (repositório moveis-cad)

Programa de projeto de móveis planejados e ambientes, em Rust, para Windows (Linux e iPad preparados). Será vendido para várias marcenarias: nada pode ficar fixo para uma empresa, um fornecedor de corte ou uma máquina. O que varia vira campo de perfil, de catálogo ou de configuração.

Tudo em português: código, comentários, telas, commits e PRs.

## Como o trabalho anda

- Fable planeja, Haiku 5.5 em esforço alto programa, Opus 5.6 em esforço alto revisa. Quem programou não revisa.
- **Mescla (liberada pelo Felipe em 04/12 e confirmada em 22/12/2026):** dentro do que ele pediu, a thread edita, faz commit, abre o PR e o mescla sem perguntar, quando o Opus já revisou, as correções foram aplicadas e os testes locais passaram. Não precisa esperar o GitHub Actions. Depois, avise que mesclou. PR que diz "só com o ok do Felipe" espera o ok.
- Precisam do ok do Felipe: dependência nova, subir versão de dependência fixada, publicar release, apagar dados e mudar o escopo combinado. Pergunte por card de decisão, porque ele acompanha pelo celular.
- Um tema por PR, pequeno e reversível, com teste junto. Se a `main` ficar vermelha depois da sua mescla, corrigir vem antes da próxima tarefa.
- Descrição do PR: o que muda para quem usa, versões que subiram, testes que rodaram e o resultado, e o que ficou de fora ou não foi testado.

## Compilar e testar

Rust 1.97. No Linux, instale `libfontconfig1-dev` e `pkg-config`. Exporte antes, senão o `target` passa de 50 GB:

```bash
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
```

Durante o trabalho, rode só o pacote mexido (`cargo test -p <pacote> --locked`). Antes do PR, rode tudo o que se aplica:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked --exclude openskp --exclude sketchcraft-core -- -D warnings
cargo test --workspace --locked --no-fail-fast --exclude leitor_dwg --exclude leitor_ifc
cargo test -p leitor_dwg --locked     # se mexeu nele ou em dependência
cargo test -p leitor_ifc --locked     # idem
cargo check --locked --target wasm32-unknown-unknown -p web            # app do iPad
cargo check --locked --target wasm32-unknown-unknown -p editor --no-default-features
AXIORDOS_EXIGIR_GPU=1 cargo test --locked -p vista3d -p editor         # precisa de mesa-vulkan-drivers sem placa
```

Sem `AXIORDOS_EXIGIR_GPU=1` os testes de GPU passam em silêncio quando não há placa. Mexeu no DXF: rode também a auditoria com ezdxf do `ci.yml`. Abrir o programa: `cargo run --release -p app`.

## Onde fica cada coisa

- `modelo` é a base e não depende de nenhum outro pacote nosso. `modelo` e `chapas` não leem disco nem abrem janela.
- Telas em Slint ficam só no `app` (o programa) e no `instalador`. O `editor` não tem tela nem GPU. O `vista3d` desenha. O `web` é o app do iPad.
- `chapas` gera caixas e furação; `fabricacao` gera lista, DXF, etiquetas e CNC; `arquivo` grava e abre o `.axarq`.
- O comentário `//!` no topo do `lib.rs` de cada pacote explica o resto. Especificações por tema em `docs/especificacoes/`: leia a do tema antes de mexer.
- `third_party/openskp` e `third_party/sketchcraft-core`: não edite o `src/`.

## Regras que já custaram defeito

- **Formato do arquivo.** Campo novo opcional, que não é gravado quando ausente, não sobe versão. Qualquer outra mudança sobe `modelo::VERSAO_FORMATO`, ganha uma conversão em `crates/arquivo/src/conversao.rs` e um exemplo novo em `crates/arquivo/tests/dados/`. Exemplos antigos nunca são regravados: eles provam que o projeto antigo do cliente ainda abre.
- **Motor.** Se a mesma receita passar a gerar chapa, ferragem ou usinagem diferente, sobe `chapas::VERSAO_MOTOR`, com a linha explicando no comentário da constante.
- Duas threads podem querer o mesmo número de versão: junte a `main` e confira antes de abrir o PR.
- **Unidades.** Chapa e usinagem em `Medida` (micrômetros inteiros). Posição e malha em `f64`, milímetros, Z para cima.
- **Ângulo.** `Transformacao::rotacao_z` recebe graus; `atan2` devolve radianos. Converta.
- **Altura.** A posição de móvel e de objeto é relativa ao piso do nível do ambiente. Quem soma a cota é o `modelo` (`posicao_do_movel_na_obra`, `cota_do_ambiente`), nunca a tela.
- **Problema visual se resolve no desenho.** Não mude a malha da cena: o corte 2D e a fita métrica medem nela.
- Mudança só visual não pode alterar a saída de fabricação.

## Licenças e segurança

- Aceitas: MIT, Apache-2.0, BSD, Zlib, ISC, Unlicense. MPL-2.0 caso a caso (aprovadas: acadrust e ifc-lite). GPL, LGPL e AGPL não entram, nem trecho copiado.
- Não leia o código do OpenCADStudio nem do LibreDWG. A regra é sala limpa: só a especificação de comportamento.
- O repositório é público. Arquivo de cliente (`.skp`, `.dwg`, `.ifc`), segredo e dado pessoal nunca entram no Git.
- Biblioteca que exige crédito entra na tela Sobre e no instalador no mesmo PR.
