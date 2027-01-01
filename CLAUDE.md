# Axiordos Arq (repositório moveis-cad)

Programa de projeto de móveis planejados e ambientes, em Rust, para Windows (Linux e iPad preparados). Será vendido para várias marcenarias: nada pode ficar fixo para uma empresa, um fornecedor de corte ou uma máquina. O que varia vira campo de perfil, de catálogo ou de configuração.

Tudo em português: código, comentários, telas, commits e PRs.

## Como o trabalho anda

- Equipe: Fable escreve o plano com o Felipe, Opus 5.6 elabora os contratos consultando um Fable, Haiku 5.5 programa, outro Opus 5.6 revisa. Papéis: `.claude/rules/hierarchy.md`. Contrato e premissas: `.claude/rules/contrato-de-tarefa.md`. Exceção que o Felipe der para uma frente específica, anotada na memória do projeto, vale sobre isso.
- **Mescla (liberada pelo Felipe em 04/12 e confirmada em 22/12/2026):** dentro do plano ou do pedido que ele aprovou, a thread cria a branch, edita, faz commit e push, abre o PR e o mescla (squash) sem perguntar, quando o Opus já revisou, as correções foram aplicadas e os testes locais passaram. Não precisa esperar o GitHub Actions. Depois, avise que mesclou. PR que diz "só com o ok do Felipe" espera o ok.
- Continuam precisando do ok dele: o plano de funcionalidade nova, antes de programar; dependência nova ou mudança em dependência fixada; publicar release; apagar dados; permissões; mudar o escopo; e tudo o que esta página não libera. Pergunte sempre por card de decisão, porque ele acompanha pelo celular.
- Um tema por PR, pequeno e reversível, com teste junto. Se a `main` ficar vermelha depois da sua mescla (o Windows só roda lá), corrigir vem antes da próxima tarefa.
- **Issue `main vermelha`** (o GitHub abre sozinho quando um fluxo falha na `main`): veja se há alguma aberta antes de começar tarefa nova (`gh api 'repos/felipebosini-rgb/moveis-cad/issues?labels=main-vermelha&state=open'`), e quem for cuidar comenta nela. Só feche com a correção mesclada ou com a causa escrita. Teste de sorteio que falhou e depois passou é defeito, não azar: guarde a entrada que falhou num teste fixo.
- **Limite de tamanho:** arquivo novo `.rs` ou `.slint` em `crates/` até 1.500 linhas (sem os testes) e função até 200. O que já passava tem teto próprio em `scripts/limites/tamanho.txt`, que só desce. Passou: mova código para um arquivo próprio, sem misturar com mudança de comportamento. Teto não sobe sem o ok do Felipe. Antes do PR: `python3 -I scripts/limites/conferir_tamanho.py`.
- Descrição do PR: o que muda para quem usa, versões que subiram, testes que rodaram e o resultado, e o que ficou de fora ou não foi testado.

## Compilar e testar

Rust 1.100. No Linux, instale `libfontconfig1-dev` e `pkg-config`. Exporte antes, senão o `target` cresce várias vezes e enche o disco:

```bash
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
```

Durante o trabalho, rode só o pacote mexido (`cargo test -p <pacote> --locked`). Antes do PR, rode tudo o que se aplica. O `testar.py` roda os testes dos pacotes que a mudança afeta (os mexidos e os que dependem deles, inclusive os leitores), 4 programas por vez; a suíte inteira roda no GitHub a cada mescla, menos quando só mudam `.md` ou `docs/`. `--tudo` roda aqui todos os pacotes:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked --exclude openskp --exclude sketchcraft-core -- -D warnings
git fetch origin main && AXIORDOS_EXIGIR_GPU=1 python3 scripts/testar/testar.py   # sem placa, instale mesa-vulkan-drivers; --listar só mostra os pacotes
rustup target add wasm32-unknown-unknown   # uma vez
cargo check --locked --target wasm32-unknown-unknown -p modelo -p chapas -p importador -p vista3d -p editor -p cad2d -p arquivo -p catalogo -p fabricacao -p quantitativos -p ifc -p inspecao -p acervo -p web -p croqui -p croqui_movel -p ponte
cargo check --locked --target wasm32-unknown-unknown -p editor --no-default-features   # como no iPad
cargo deny --locked check advisories licenses   # mexeu em dependência (cargo install --locked cargo-deny@0.22.3)
```

Sem `AXIORDOS_EXIGIR_GPU=1` os testes de GPU passam em silêncio quando não há placa. O `testar.py` avisa "NÃO RODOU" do que precisa de uma chave: mexeu na leitura do Revit do `app`, rode também os dois `cargo test` do job `app_rvt` do `ci.yml`. Mexeu no DXF do `cad2d`: rode também a auditoria com ezdxf do `ci.yml` (ela não confere o DXF de corte, que é do `fabricacao`). Abrir o programa: `cargo run --release -p app`.

Nunca apague, ignore ou afrouxe um teste para ele passar. Teste de tempo que falhou com a máquina ocupada: rode de novo sozinho antes de mexer no código. Teste novo com limite de tempo de até 2 s entra na lista `SOZINHOS` do `testar.py`. Teste pesado ou que só mede velocidade em release leva `#[cfg_attr(debug_assertions, ignore = "rodada diária: ...")]` e roda no fluxo `rodada-diaria`; deixe no dia a dia uma versão pequena que prove a mesma regra.

## Onde fica cada coisa

- `modelo` é a base e não depende de nenhum outro pacote nosso. `modelo` e `chapas` não leem disco nem abrem janela.
- Telas em Slint ficam só no `app` (o programa) e no `instalador`. O `editor` não tem tela nem GPU. O `vista3d` desenha. O `web` é o app do iPad.
- `chapas` gera caixas e furação; `fabricacao` gera lista, etiquetas, plano de corte, DXF de corte e trajetória da fresa e G-code por modelo de texto (`docs/especificacoes/saida-gcode.md`); `cad2d` cuida da planta, das pranchas, do DXF de desenho e do PDF; `arquivo` grava e abre o `.axarq`.
- O comentário `//!` no topo do `lib.rs` (no `app`, `main.rs`) explica o resto de cada pacote. Especificações por tema em `docs/especificacoes/` e `docs/`: leia a do tema antes de mexer.
- `third_party/openskp`: nunca edite o `src/`. `third_party/sketchcraft-core`: só com a mudança registrada no `VENDORED.md`.

## Regras que já custaram defeito

- **Formato do arquivo.** Um programa antigo ignora campo que não conhece e o apaga ao salvar. Por isso, mudança que afete medida, chapa, ferragem, usinagem ou desenho sobe `modelo::VERSAO_FORMATO`, mesmo com campo opcional: a versão maior faz o programa antigo recusar o arquivo em vez de estragá-lo. Cada subida ganha a conversão em `crates/arquivo/src/conversao.rs` (projeto e diário) e um exemplo novo em `crates/arquivo/tests/dados/`. Só não sobe o campo opcional cuja perda não estraga o projeto (ex.: `Material::aparencia`), não gravado quando ausente. Na dúvida, sobe. `crates/arquivo/tests/campos_gravados.rs` falha quando um campo gravado muda sem a versão subir; se ele não estraga o projeto antigo, registre em `campos_gravados/excecoes.txt` com o motivo. Exemplos antigos nunca são regravados: eles provam que o projeto antigo do cliente ainda abre.
- **Motor.** Mudança em `chapas` que possa alterar chapa, ferragem ou usinagem de uma receita, ou recurso novo que o motor gera, sobe `chapas::VERSAO_MOTOR`, com a linha explicando no comentário da constante.
- Duas threads podem querer o mesmo número de versão: junte a `main` e confira antes de abrir o PR.
- **Unidades.** Chapa e usinagem em `Medida` (micrômetros inteiros). Posição e malha em `f64`, milímetros, Z para cima.
- **Ângulo.** `Transformacao::rotacao_z` recebe graus; `atan2` devolve radianos. Converta.
- **Altura.** A posição de móvel e de objeto é relativa ao piso do nível do ambiente. Quem soma a cota é o `modelo` (`posicao_na_obra`, `posicao_do_movel_na_obra`, `cota_do_ambiente`), nunca a tela.
- **Problema visual se resolve no desenho.** Não mude a malha da cena: o corte 2D e a fita métrica medem nela.
- Mudança só visual não pode alterar a saída de fabricação.

## Licenças e segurança

- Aceitas: MIT, Apache-2.0, BSD, Zlib, ISC, Unlicense, BSL-1.0, CC0 e Unicode-3.0. Em "A OR B", basta uma ser aceita. O Slint usa a licença royalty-free, com crédito obrigatório. Só no pacote do Cycles (foto final), também libpng, IJG e libtiff, com crédito na tela Sobre (Felipe, 31/12/2026). As DLLs do Visual C++ (Microsoft) também só vão nesse pacote, sem alteração (Felipe, 01/01/2027). MPL-2.0 caso a caso (aprovadas: acadrust e ifc-lite). GPL, LGPL e AGPL não entram, nem trecho copiado.
- Não abra o código do OpenCADStudio nem do LibreDWG (GPL). A regra é sala limpa: leia só a especificação de comportamento, em `/mnt/project-files/openCADStudio-especificacao/`; se não achar, peça.
- O repositório é público, e os PRs também. Arquivo de cliente (`.skp`, `.dwg`, `.ifc`), segredo e dado pessoal nunca entram no Git nem no texto do PR. O `.gitignore` barra `.skp`, `.rvt`, `.rfa`, `.rte` e `.dwg`; `.ifc` não é barrado. Confira o `git status` antes do commit.
- Dependência direta nova que vai no programa entregue entra na tela Sobre e nos créditos do instalador no mesmo PR.
