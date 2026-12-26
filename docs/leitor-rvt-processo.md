# Leitura do Revit em outro processo

Status: 26/12/2026, etapa "PR 8" do plano de abrir arquivos do Revit: a leitura e a tela que a usa. Código em `crates/app/src/leitura_rvt/` (o processo), `crates/app/src/revit_ui.rs` (os textos) e `crates/app/src/ifc_ui.rs` (a tela, a mesma do IFC), só com a chave `rvt` do `app`, **desligada por padrão**. Sem ela, o programa entregue não ganha dependência nem comportamento.

## Por que

Quando falta memória, o sistema derruba o processo inteiro, e nenhum código de dentro dele evita isso. A leitura de um `.rvt` já chegou a 1,6 GB. Por isso o programa chama a si mesmo, sem janela, só para ler o arquivo: se a leitura cair, o projeto aberto fica igual, e cancelar é matar o processo.

A proteção vale para a leitura do `.rvt`. A conversão do IFC para os nossos objetos continua no programa.

## Como funciona

1. O programa cria uma pasta de leitura e grava nela o **pedido**: o caminho do `.rvt` e o prazo.
2. Chama a si mesmo com `--axiordos-interno-ler-revit <pasta>`. Reconhecer esse argumento é a primeira coisa do `main`, antes da configuração, da janela e da placa de vídeo.
3. No Windows, põe o filho num *Job Object* com teto de 4 GB. Só então manda o sinal de começar, um byte pela entrada padrão. O filho não lê nada antes dele.
4. O filho confere o ano do arquivo, que sai em milissegundos, e recusa logo a versão que o programa não aceita (ver "Versões"). Depois lê o arquivo com o `leitor_rvt` e grava a **resposta**: o IFC e o relatório inteiro, ou a mensagem de erro.
5. O programa confere a resposta (assinatura com versão, tamanho exato, SHA-256 do IFC e do relatório, todos os campos) e apaga a pasta. Resposta cortada, a mais ou estragada é erro, nunca projeto pela metade.

O argumento passado à mão não faz nada: sem uma pasta de leitura com um pedido de verdade, o programa sai com código 2, sem ler nem gravar.

## Limites

| O quê | Valor |
|---|---|
| Tempo, contado pelo programa desde o início até a resposta lida | 180 s |
| Folga da tela depois do prazo, se a thread de trabalho estiver presa | 5 s |
| Prazo do próprio filho, se o programa não o matar | 190 s |
| Tamanho do arquivo e do IFC | os do `leitor_rvt` (500 MB e 1 GB) |
| Tamanho do relatório | 16 MB (o maior das 23 amostras tem 84 KB) |
| Memória do filho, **só no Windows** | 4 GB |

- **Cancelar** não espera a leitura: o filho é morto na hora. Soltar o `EmCurso` também cancela.
- **A tela nunca passa do prazo mais a folga:** se a thread de trabalho ficar presa numa chamada do sistema (disco de rede que não responde, por exemplo), `passo()` devolve o tempo esgotado assim mesmo.
- **O programa sumiu:** a entrada padrão do filho fecha e ele se encerra. No Windows, o sistema também o encerra quando o *Job Object* fecha.
- Se o *Job Object* não puder ser criado, a leitura não começa.
- O filho não tem cano que encha: a saída padrão é descartada, e a de erro vai para um arquivo da pasta, com limite.

## Falta de memória

A mensagem própria ("Faltou memória para ler este projeto") sai em dois casos: o filho escreveu, ao cair, o texto que a biblioteca padrão do Rust usa quando uma alocação falha; ou, no Windows, caiu depois de passar de 90% do teto. Um teste confere o texto, que pode mudar numa versão nova do Rust.

**Fora do Windows não há teto.** No Linux, quem esgota a memória costuma ser morto pelo sistema, sem aviso: a mensagem é a de leitura que parou no meio.

## Erro do sistema

`Falha::detalhe_tecnico()` guarda, para o suporte, a etapa que falhou e o número que o sistema deu, sem nome nem caminho. O texto para a pessoa não muda. O filho manda o número dele numa linha da saída de erro (`axiordos-erro-do-sistema=`), e sai com um código por motivo:

| Código | O que houve |
|---|---|
| 0 | respondeu (com o projeto ou com a recusa) |
| 2 | não havia um pedido de verdade |
| 3 | não conseguiu gravar a resposta |
| 4 | passou do próprio prazo |
| 5 | o programa sumiu |
| 6 | não conseguiu ligar as vigias; nada foi lido |
| 7 | o relatório passou do limite |

## Pasta da leitura

- Fica na pasta de cache do usuário (`%LOCALAPPDATA%\AxiordosArq\leitura-revit` no Windows), e não na temporária do sistema, que pode ser de todos. No Unix, só o dono entra. No Windows, vale a permissão que ela herda da pasta do usuário.
- O nome é sorteado, e criar falha se ele já existir.
- É apagada em todo caminho de uma leitura que chega ao fim: sucesso, erro, cancelamento e prazo.
- **Fechar o programa no meio da leitura:** a thread de trabalho morre com o programa, antes de apagar a pasta. Por isso o `main` chama `EstadoIfc::encerrar()` nos dois fins dele (depois do `app.run()` e no caminho de erro, que sai por `process::exit`): ela cancela tudo e espera até 1 s, somando as leituras já canceladas, pela limpeza. Se 1 s não bastar, o filho se encerra sozinho, mas a pasta, com o pedido e talvez parte do IFC, fica até a próxima abertura.
- Se o programa cair no meio, a sobra é limpa na próxima abertura. Quem lê segura um bloqueio do sistema num arquivo da pasta, então a limpeza não toca na de outra janela aberta do programa. Ela só apaga os arquivos que conhece e não segue ligações.
- O nome e o caminho do arquivo do cliente não vão para log. Ficam no pedido (e talvez na saída de erro do filho), e somem com a pasta.

## Versões

Decididas em `leitura_rvt/versao.rs`, pelo ano gravado no arquivo. O filho confere antes de ler, e a tela confere de novo com o ano do relatório.

| Ano | O que acontece |
|---|---|
| 2024 | Entra, com o aviso "Leitura do Revit em teste: confira as medidas antes de orçar ou cortar" |
| 2015 a 2023 e 2025 a 2027 | Entra, com o aviso forte "Versão não conferida" |
| Outros, ou sem ano | Recusada, com o passo a passo para exportar o IFC no Revit |

O `leitor_rvt` aceita também de 2008 a 2014; a recusa desses anos é do programa.

## A tela

A pessoa escolhe o `.rvt` pelo mesmo caminho do IFC (Abrir, ou "Trazer arquivo para este projeto").

**Pelo Abrir**, o arquivo vai para um projeto novo, e o que está aberto só sai quando a leitura e a conversão deram certo (`Passo::Trocar`, `arquivo_ui::trocar_pelo_novo`). Recusa, falha e cancelamento até ali o deixam como estava, com o que não foi salvo. É a mesma ordem de abrir um `.axarq`:

- "Salvar alterações?" vem antes da leitura. Durante ela a pessoa não edita: a tela é modal (`Dialogo`, em `ifc.slint`, cobre a janela e o menu), as teclas da vista param em `algum_dialogo_aberto` e as do arquivo em `filtro_da_janela::pode_agir`.
- "Não salvar" só vale para o que havia quando a pessoa respondeu. Se um trabalho de bloco que já estava em curso mudar o projeto durante a leitura, ele fecha com a recuperação guardada, e a faixa diz.
- O X da janela cancela essa leitura antes de perguntar por salvar, e o aviso de trava perdida espera ela acabar: a troca não cai no meio de uma pergunta sobre o projeto que sai.
- Cancelar já na prévia deixa o projeto novo, vazio, e a faixa diz isso. O IFC comum continua trocando o projeto antes de ler.

As fases são as de `ifc_ui::Fase`:

1. **Lendo**, no processo filho, com o tempo corrido.
2. **Montando**: o IFC vira objetos nossos (`editor::ler_ifc_do_revit`), numa thread de trabalho do programa.
3. **Comparando**: a prévia contra uma cópia do projeto, também em thread. Se o projeto ou os níveis marcados mudarem no meio, a conta é refeita, e Importar espera.
4. **Prévia**, ou **falha**, com a mensagem, o passo a passo do IFC e o detalhe para o suporte. Nada entra no projeto antes de a pessoa confirmar.

- **Cancelar** vale em todas as fases e fecha a tela na hora. A leitura e a conversão canceladas ficam guardadas até acabarem, e o que elas entregarem é jogado fora. A conversão não para no meio: a próxima espera a cancelada terminar.
- **A prévia mostra** o ano; as paredes editáveis, como malha de referência e a conferir, por motivo, com a explicação curta de cada um; as de comprimento não garantido (`JaEmMalha`); o que pode faltar no modelo; os objetos que vieram de um IFC e passariam a ser do Revit; a comparação e os avisos.
- **`Comparacao::recusa`** desliga Importar e diz qual objeto impede, sem nome de campo. Vale também para o IFC comum.
- **A prévia e a faixa** dizem o mesmo número de itens a conferir: os que esta importação põe na lista, um por objeto e motivo (`editor::novos_a_conferir`, que aplica numa cópia). O que já estava nela não conta.
- **A prévia que falha** diz isso, e mexer num nível tenta de novo. Se o projeto mudou depois da prévia, Importar não aplica: refaz a prévia e avisa.
- **Aplicar** ainda roda na thread da janela, como no IFC: num projeto grande a janela para enquanto os objetos entram. A tela mostra "Importando…" antes de começar.

Tempos em release, com 12 amostras de 6 a 132 MB (4 núcleos, Linux; em debug, a leitura da maior de arquitetura passa de 60 s):

| Etapa | Menor | Maior |
|---|---|---|
| Ano do arquivo | 7 ms | 0,5 s |
| Leitura no outro processo | 2 s | 50 s |
| Conversão | 0,4 s | 7,4 s |
| Prévia (comparação com um projeto vazio) | 5 ms | 36 ms |
| Aplicar (a janela para) | 0,4 s | 14,3 s |

Para quem usa, a espera é maior que o "Aplicar", porque inclui montar o primeiro quadro: do clique em Importar até a janela voltar com o projeto na tela, na maior amostra de arquitetura, foram 20,7 s e 22,8 s (duas vezes, release, Linux, 4 núcleos, com o desenho feito pelo processador; não medido no Windows). É por isso que a tela avisa "até um minuto".

## Instalador

O instalador de venda sai **sem** a chave. O `release-windows.yml` tem a entrada `leitura_revit`, desligada por padrão, que gera um instalador com outro nome (`teste-revit`) e não aceita ser publicado como release. O `empacotar` confere pelos bytes do programa se o leitor está dentro: recusa empacotar um programa com o leitor sem o pedido expresso, e o contrário. Os créditos da `rvt` só aparecem quando o leitor está lá.

## Testes

```
cargo test -p app --locked --features rvt leitura_rvt      # o pai contra filhos bons e defeituosos
cargo test -p app --locked --features rvt --test leitura_rvt   # o executável de verdade no papel do filho
cargo test -p app --locked --features rvt -- revit_ui ifc_ui tipo_de_arquivo   # os textos, as fases e o cancelamento
```

Com projetos de verdade, que não entram no repositório (ler, converter, prévia, aplicar, salvar e reabrir igual, um por vez):

```
LEITOR_RVT_REAIS=/pasta cargo test --release -p app --locked --features rvt --bin axiordos-arq -- --ignored --nocapture arquivos_de_verdade
```

Só rodam no Windows, pelo CI: o teto (`o_teto_do_windows_derruba_so_o_filho` e `quem_encosta_no_teto_e_sai_calado_ficou_sem_memoria`), o encerramento junto com o programa (`o_windows_encerra_o_filho_junto_com_o_programa`) e a limpeza com junção (`a_limpeza_nao_segue_juncao`).
