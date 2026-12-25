# Leitura do Revit em outro processo

Status: 25/12/2026, etapa "PR 7" do plano de abrir arquivos do Revit. O mecanismo está pronto; a tela que o usa vem na etapa seguinte. Código em `crates/app/src/leitura_rvt/`, só com a chave `rvt` do `app`, **desligada por padrão**. Sem ela, o programa entregue não ganha dependência nem comportamento.

## Por que

Quando falta memória, o sistema derruba o processo inteiro, e nenhum código de dentro dele evita isso. A leitura de um `.rvt` já chegou a 1,6 GB. Por isso o programa chama a si mesmo, sem janela, só para ler o arquivo: se a leitura cair, o projeto aberto fica igual, e cancelar é matar o processo.

A proteção vale para a leitura do `.rvt`. A conversão do IFC para os nossos objetos continua no programa.

## Como funciona

1. O programa cria uma pasta de leitura e grava nela o **pedido**: o caminho do `.rvt` e o prazo.
2. Chama a si mesmo com `--axiordos-interno-ler-revit <pasta>`. Reconhecer esse argumento é a primeira coisa do `main`, antes da configuração, da janela e da placa de vídeo.
3. No Windows, põe o filho num *Job Object* com teto de 4 GB. Só então manda o sinal de começar, um byte pela entrada padrão. O filho não lê nada antes dele.
4. O filho lê o arquivo com o `leitor_rvt` e grava a **resposta**: o IFC e o relatório inteiro, ou a mensagem de erro.
5. O programa confere a resposta (assinatura com versão, tamanho exato, SHA-256 do IFC e do relatório, todos os campos) e apaga a pasta. Resposta cortada, a mais ou estragada é erro, nunca projeto pela metade.

O argumento passado à mão não faz nada: sem uma pasta de leitura com um pedido de verdade, o programa sai com código 2, sem ler nem gravar.

## Limites

| O quê | Valor |
|---|---|
| Tempo, contado pelo programa desde o início | 180 s |
| Prazo do próprio filho, se o programa não o matar | 190 s |
| Tamanho do arquivo e do IFC | os do `leitor_rvt` (500 MB e 1 GB) |
| Memória do filho, **só no Windows** | 4 GB |

- **Cancelar** não espera a leitura: o filho é morto na hora. Soltar o `EmCurso` também cancela.
- **O programa sumiu:** a entrada padrão do filho fecha e ele se encerra. No Windows, o sistema também o encerra quando o *Job Object* fecha.
- Se o *Job Object* não puder ser criado, a leitura não começa.
- O filho não tem cano que encha: a saída padrão é descartada, e a de erro vai para um arquivo da pasta, com limite.

## Falta de memória

A mensagem própria ("Faltou memória para ler este projeto") sai em dois casos: o filho escreveu, ao cair, o texto que a biblioteca padrão do Rust usa quando uma alocação falha; ou, no Windows, caiu depois de passar de 90% do teto. Um teste confere o texto, que pode mudar numa versão nova do Rust.

**Fora do Windows não há teto.** No Linux, quem esgota a memória costuma ser morto pelo sistema, sem aviso: a mensagem é a de leitura que parou no meio.

## Pasta da leitura

- Fica na pasta de cache do usuário (`%LOCALAPPDATA%\AxiordosArq\leitura-revit` no Windows), e não na temporária do sistema, que pode ser de todos. No Unix, só o dono entra. No Windows, vale a permissão que ela herda da pasta do usuário.
- O nome é sorteado, e criar falha se ele já existir.
- É apagada em todo caminho: sucesso, erro, cancelamento e prazo.
- Se o programa cair no meio, a sobra é limpa na próxima abertura. Quem lê segura um bloqueio do sistema num arquivo da pasta, então a limpeza não toca na de outra janela aberta do programa. Ela só apaga os arquivos que conhece e não segue ligações.
- O nome e o caminho do arquivo do cliente não vão para log. Ficam no pedido (e talvez na saída de erro do filho), e somem com a pasta.

## Para a tela

- `EmCurso::iniciar(caminho)` começa; o tique da janela chama `passo()`, que devolve o progresso ou o fim; `cancelar()` faz o `passo()` seguinte já devolver o fim.
- `ler(caminho, &cancelar)` é a mesma leitura sem thread própria, para seguir com a conversão do IFC na mesma thread de trabalho. Bloqueia: nunca na thread da janela.
- O `Display` da `Falha` é a mensagem para a pessoa.
- A linha `#[expect(dead_code, ...)]` do módulo, no `main.rs`, sai quando a tela usar tudo.

## Testes

```
cargo test -p app --locked --features rvt leitura_rvt      # o pai contra filhos bons e defeituosos
cargo test -p app --locked --features rvt --test leitura_rvt   # o executável de verdade no papel do filho
```

O teto do Windows só é testado no Windows (`o_teto_do_windows_derruba_so_o_filho`), pelo CI.
