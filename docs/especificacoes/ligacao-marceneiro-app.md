# Ligação com o marceneiro.app (protocolo 1)

Texto normativo do protocolo 1, usado pelo Axiordos para abrir um projeto do marceneiro.app, devolver uma versão nova e encerrar a autorização. Este documento diz o comportamento exigido dos dois lados. Não diz como cada lado o implementa.

Os exemplos com valores inventados estão em `crates/ligacao/tests/dados/protocolo-v1/`. Eles são a referência do formato: quem gera ou lê JSON do protocolo confere contra eles, por valor.

## Para que serve

Quem trabalha no marceneiro.app clica em **Abrir no Axiordos** num projeto. O Axiordos abre o desenho direto, sem a pessoa baixar e procurar arquivo. Quando a pessoa termina, o Axiordos devolve a versão nova ao projeto.

O protocolo não tem segredo embutido. A segurança depende de códigos de uso único, de sessões presas a um projeto e a um computador, e de conferências do servidor a cada pedido. Por isso este documento pode ser público.

## O link

```
axiordos://v1/abrir?s=<servidor>&c=<codigo>
```

- Tudo em ASCII, até 300 caracteres. Só entram `A-Z a-z 0-9 . : / ? = & - _`. Qualquer outro caractere, inclusive `%`, aspas, espaço e barra invertida, recusa o link.
- O esquema é `axiordos://` em minúsculas. A versão é `v1`.
- Versão `v` seguida de 1 a 4 dígitos, sem zero à esquerda, maior que 1: o programa mostra "Este link pede um Axiordos mais novo". Isso vale mesmo que o resto do link seja diferente do conhecido.
- Só existe a ação `abrir`. Criar projeto novo não é ação do link: quem decide é o servidor, na resposta da troca.
- Exatamente dois parâmetros, `s` e `c`, nessa ordem, uma vez cada. Parâmetro a mais, faltando ou fora de ordem: recusado.

### Servidor (`s`)

- Só letras minúsculas, números, ponto e hífen em cada parte, com pelo menos um ponto. Dois-pontos só para a porta.
- Até 253 caracteres sem a porta. Cada parte entre pontos tem de 1 a 63 caracteres, sem hífen no começo nem no fim. Ponto no começo, no fim ou dois pontos seguidos: recusado.
- Porta opcional, de 1 a 65535, sem zero à esquerda. Mais de um `:`: recusado.
- Parte começando por `xn--`: recusada nesta versão, porque nome com acento pode imitar outro.
- A terminação (o último nome, como `com` ou `br`): só letras, 2 ou mais. Endereço numérico em geral é recusado, porque o Windows entende vários deles como endereço.
- Com o limite de 300 caracteres do link, o servidor com porta cabe em no máximo 232 caracteres. Quem cria o link manda o `s` em minúsculas e não cria link fora destas regras (o botão avisa).
- A única exceção é `127.0.0.1` com porta obrigatória, para o próprio computador. Para ele o programa usa `http://`; para todos os outros servidores, `https://`.
- Porta 443 some do texto canônico do servidor, porque é o mesmo servidor de quando não há porta. `a.com:443` e `a.com` são o mesmo servidor. Em `127.0.0.1`, a porta fica sempre.
- O programa monta o endereço sozinho: `https://<servidor>/axiordos/v1/`, ou `http://127.0.0.1:<porta>/axiordos/v1/`.
- Antes de falar com um servidor que nunca foi aprovado, o programa mostra o nome por extenso e pede confirmação.

### Código (`c`)

- Exatamente 43 caracteres de `A-Z a-z 0-9 - _`. São 32 bytes aleatórios em base64url.
- O último caractere só pode ser um de `A E I M Q U Y c g k o s w 0 4 8`. Motivo: 32 bytes são 256 bits, e 43 caracteres de 6 bits carregam 258. Os 2 bits que sobram têm de ser zero, o que deixa só esses caracteres. Assim, cada código tem uma única escrita válida, e um código com caractere errado no fim é recusado sem consultar o servidor.
- O código vale 120 segundos e uma vez só (ver Autorizações).
- O código nunca aparece em mensagem de erro, em registro de log, nem em texto para a pessoa.

## Regras comuns das rotas

Prefixo `/axiordos/v1/`. As rotas ficam fora da área usada pelo navegador e não usam cookie nem chave de sessão de usuário.

- O programa manda sempre `X-Axiordos-Protocolo: 1` e `User-Agent: AxiordosArq/<versão>`. Nunca manda cookie.
- Cabeçalho `X-Axiordos-Protocolo` ausente ou não numérico: 400 `pedido`. Número que o servidor não atende: 426 `protocolo`.
- O servidor recusa com 403 `origem` todo pedido a essas rotas que traga cabeçalho `Origin`, ou cujo `Host` não seja o do próprio servidor. Consulta prévia de navegador (`OPTIONS`) é recusada. Não há compartilhamento de origem (CORS).
- Respostas sempre com `Cache-Control: no-store`.
- Nenhuma rota responde com redirecionamento. O programa trata qualquer resposta 3xx como erro e não segue o endereço indicado.
- Erros têm corpo JSON `{"erro":"<código>","mensagem":"<texto para a pessoa>"}`. O programa decide pelo código, nunca pelo texto.
- Tentativas erradas têm limite por endereço, com resposta 429 `tentativas`. O bloqueio nunca recusa um código ou uma sessão válidos: senão, um site hostil que disparasse links com códigos inventados bloquearia todo o escritório. Com 32 bytes aleatórios, essa exceção não facilita adivinhar.
- Campo desconhecido em JSON é ignorado, nos dois lados. Campo novo e opcional não muda a versão do protocolo.

### Texto e datas

- Datas são texto ISO 8601 em UTC, no formato `AAAA-MM-DDTHH:MM:SSZ`. Quem lê aceita fração de segundo e a descarta. Quem grava escreve sem fração.
- Campo opcional sai de dois jeitos. Nas respostas, quando o valor não existe, o servidor grava `null`: `arquivo` da troca, `versao_atual`, `sua_base`, `quem` e `quando` do estado. Nos campos `cliente`, `endereco`, `formato_arquivo`, `minimo` e `maximo`, o servidor omite o campo quando não há valor. Para quem lê, `null` e campo ausente valem o mesmo.
- Todo texto que chega do servidor é limpo antes de aparecer para a pessoa: troca cada caractere de controle e cada separador de linha por espaço; remove caracteres que mudam a direção do texto ou são invisíveis; junta espaços seguidos; apara as pontas; corta no limite de caracteres (não de bytes). Limites: nome da empresa, nome do projeto, cliente, nome de quem gravou: 120. Endereço: 200. Mensagem de erro: 300. Texto que ficou vazio depois da limpeza vira ausente, quando o campo é opcional.

## Rotas

### `POST /axiordos/v1/troca`

Troca o código do link por uma sessão. Usa o código como corpo, nunca na URL.

Pedido (JSON, até 4 KB = 4096 bytes): `codigo`, `programa` (versão do programa), `formato` (versão do formato do arquivo que o programa grava e lê), `instalacao` (identificador aleatório que o programa cria na primeira vez e guarda na configuração; serve para reconhecer o mesmo computador).

Resposta 200 (até 64 KB = 65536 bytes): `protocolo`, `sessao`, `expira_em`, `empresa`, `projeto` (`codigo`, `nome`, `cliente`, `endereco`), `arquivo` (`versao`, `tamanho`, `sha256`, `id_projeto`, `id_gravacao`, `formato`, `gravado_em`), `pode_devolver`, `max_envio`.

- `arquivo` é `null` quando o projeto ainda não tem desenho. O programa então cria um projeto novo.
- `sessao` tem a mesma forma do código do link: 32 bytes aleatórios em base64url, 43 caracteres, com a mesma regra do último caractere.
- `versao` (e também `versao_atual` e `sua_base`, nas outras rotas): 16 caracteres de `0-9 a-f`, minúsculos, seguidos de `.axarq`.
- `sha256`: 64 caracteres de `0-9 a-f`, minúsculos.
- `id_projeto`, `id_gravacao` e `instalacao`: UUID com hífens, em minúsculas.
- Valor fora destas formas: o programa recusa a resposta inteira.
- `projeto.codigo` tem de 1 a 64 caracteres de `A-Z a-z 0-9 - _`, sem nome reservado do Windows, sem diferença de maiúsculas: `CON`, `PRN`, `AUX`, `NUL`, `COM0` a `COM9`, `LPT0` a `LPT9`. Dois códigos que só diferem em maiúscula são códigos diferentes no servidor, mas viram a mesma pasta no Windows. Quem cuida disso é a cópia de trabalho do programa.
- `protocolo` tem de ser 1. Se for outro, o programa recusa a resposta sem tentar ler o resto dela, mesmo que o resto esteja fora do formato conhecido, e pede a atualização do Axiordos.
- `arquivo.tamanho` e `arquivo.formato` são maiores que zero; `max_envio` também.
- O código é marcado como usado antes de a resposta sair. Usar de novo: 410.
- Uma troca nova do mesmo usuário, do mesmo projeto e do mesmo computador revoga a sessão anterior daquele computador.
- `expira_em` é quando a sessão vence se não for mais usada.
- `pode_devolver` diz se a pessoa pode gravar neste projeto naquele momento.

### `GET /axiordos/v1/arquivo`

Com `Authorization: Bearer <sessao>`. Entrega sempre a versão que a troca informou, mesmo depois de uma devolução, e não a mais nova. Projeto sem desenho na troca, ou versão que já saiu das guardadas (ver Limites): 404 `versao`. `Content-Type: application/octet-stream` e `Content-Length` obrigatório. Pode ser repetido enquanto a sessão valer. O programa confere tamanho e sha256 com o que a troca informou antes de dar o arquivo por bom.

### `GET /axiordos/v1/estado`

Com a sessão. Resposta: `versao_atual`, `sua_base`, `mudou`, `quem`, `quando`, `pode_devolver`.

- `sua_base` é a versão que esta sessão abriu ou enviou por último. É `null` em projeto criado e ainda não enviado.
- `versao_atual`, `quem` e `quando` são `null` em projeto que ainda não tem desenho. Na instalação local, `quem` pode ser `null`.
- `mudou` é verdadeiro quando `versao_atual` é diferente de `sua_base`, inclusive quando `sua_base` é `null` e já existe versão atual.
- `quem` e `quando` são de quem enviou a `versao_atual` e de quando ela chegou ao servidor. `quando` não é o `gravado_em` do arquivo.
- `pode_devolver` diz se a pessoa pode gravar neste projeto naquele momento.

### `POST /axiordos/v1/devolucao`

Com a sessão. Envia a versão nova. Corpo: o arquivo inteiro, `Content-Type: application/octet-stream`, `Content-Length` obrigatório e o cabeçalho `X-Axiordos-Sha256` com 64 caracteres hexadecimais minúsculos.

Resposta 200: `versao` (a enviada), `situacao` e `versao_atual`.

- `guardada`: a versão enviada virou a atual.
- `ja_guardada`: esta gravação já estava no servidor; nada mudou. `versao` é a que já estava guardada. Se `versao` for diferente de `versao_atual`, ela não é a atual, e o programa avisa como em `conflito`. É o caso de uma resposta de `conflito` que se perdeu e foi repetida.
- `conflito`: foi guardada, mas não virou a atual, porque a base da sessão já não é a atual. Depois de `guardada` ou `conflito`, a base da sessão passa a ser a versão enviada.
- Nos três casos o arquivo está seguro no servidor, por isso a resposta é 200.
- `versao_atual` vem sempre preenchida na devolução.
- Cada envio vira versão nova do projeto.
- No primeiro envio, o projeto adota o `id_projeto` do arquivo. O mesmo `id_projeto` em outro projeto do sistema não é motivo de recusa.

### `POST /axiordos/v1/encerrar`

Com a sessão. Revoga a própria sessão. Resposta 200 `{"ok":true}`. O programa chama quando a pessoa desfaz a ligação do projeto.

## O que o servidor lê do arquivo

O `.axarq` é um ZIP com `manifesto.json` na raiz (JSON, até 64 KB = 65536 bytes, descompactado). As entradas usam o método 0 (sem compressão) ou 8 (deflate). O servidor usa só estes campos:

- `formato`: tem de ser o texto `axiordos-arq-projeto`.
- `versao_formato`: número. É o que o protocolo chama de `formato` (em `arquivo` da troca), e não o `formato` do manifesto. O servidor guarda o número e não recusa versão que não conhece.
- `id_projeto` e `id_gravacao`: identificadores do projeto e desta gravação.
- `gravado_em`: quando a gravação foi feita.

ZIP ilegível, manifesto ausente, ilegível, grande demais ou de outro formato: 415 `arquivo_invalido`. O servidor não abre o desenho.

## Erros

| HTTP | `erro` | Quando | O que o programa faz |
|---|---|---|---|
| 400 | `pedido` | JSON ou cabeçalho fora do contrato | Mostra o erro; não repete |
| 401 | `autorizacao` | Sessão ausente, desconhecida, vencida ou revogada. Um código só, para não revelar qual | "A autorização venceu. Abra o projeto de novo pelo marceneiro.app." A cópia local fica intacta |
| 403 | `origem` | `Origin` presente ou `Host` errado | Erro |
| 403 | `sem_permissao` | O usuário perdeu o acesso ou não pode gravar | Mostra a mensagem |
| 404 | `versao` | A versão presa à sessão não existe mais, ou a troca não trouxe desenho | Pede um clique novo no botão no marceneiro.app |
| 404 | `projeto` | O projeto foi apagado | Mostra; a cópia local fica |
| 409 | `formato_novo` | Na troca: o arquivo é de formato maior que o do programa. Corpo traz `formato_arquivo` | "Atualize o Axiordos" |
| 409 | `outro_projeto` | Na devolução: o `id_projeto` do arquivo é diferente do que este projeto já tem. Nada foi guardado | Orienta a usar a tela do marceneiro.app, que pergunta antes de substituir o desenho |
| 409 | `gravacao_repetida` | Mesma `id_gravacao` com conteúdo diferente | Mostra; nada foi guardado |
| 410 | `codigo` | Código já usado, vencido, desconhecido ou fora da forma | "Este link já foi usado ou venceu. Clique de novo no botão." |
| 411 | `tamanho` | Falta `Content-Length` | Erro |
| 413 | `grande` | Acima de `max_envio` | Mostra o limite |
| 415 | `arquivo_invalido` | O arquivo não é um `.axarq` legível (ver "O que o servidor lê do arquivo") | Mostra |
| 422 | `conferencia` | Tamanho ou sha256 não batem com o corpo | Repete uma vez |
| 426 | `protocolo` | `X-Axiordos-Protocolo` não suportado. Corpo traz `minimo` e `maximo` | "Atualize o Axiordos" |
| 429 | `tentativas` | Limite por endereço | "Aguarde 10 minutos" |
| 503, 507 | `gravacao` | Disco do servidor cheio ou com falha | Pode repetir depois |

- Código de erro que o programa não conhece (servidor mais novo) é tratado como erro: a mensagem vai para a pessoa e nada é repetido sozinho.
- A mensagem é só texto para a pessoa. A decisão é sempre pelo código.
- O programa nunca mostra, nem grava, o código do link ou a sessão em caso de erro.

## Autorizações: prazo, uso, guarda e revogação

| | Código do link | Sessão |
|---|---|---|
| Para quê | Trocar por uma sessão | Baixar a versão, consultar e devolver |
| Quem cria | A tela do marceneiro.app, com a pessoa logada (nuvem) ou no próprio computador (instalação local) | O servidor, na troca |
| Prazo | 120 segundos | 30 dias desde o último uso, no máximo 90 dias desde a criação |
| Uso | Uma vez | Várias, enquanto valer |
| Presa a | Projeto, usuário e versão atual naquele momento | Projeto, usuário, computador (`instalacao`) e base |
| No servidor | Só o sha256 do código | Idem |
| No computador | Não é guardado: só passa pela linha de comando | Guardada no computador, protegida para o usuário do Windows |
| Vai em URL? | Sim, no link (por isso curto e de uso único) | Nunca. Só no cabeçalho `Authorization` |
| Revogação | Vence sozinho | Botão "Encerrar" na lista de quem está com o projeto; nova troca do mesmo computador; troca de senha ou de perfil do usuário; usuário removido; projeto apagado; `encerrar` pelo programa |

Em cada pedido com sessão, o servidor confere de novo, na hora, se o usuário ainda existe e ainda tem a permissão. A sessão dá acesso só àquele projeto. Não lê clientes, valores nem outros projetos.

## Limites

- Arquivo: até o `max_envio` informado na troca. O teto do protocolo é de 400 MB (419430400 bytes).
- Download no programa: recusa se o tamanho anunciado passar de 400 MB (419430400 bytes) ou se chegarem mais bytes que o anunciado. Tempo: 10 segundos para conectar, 30 segundos sem receber nada. Cancelar a qualquer momento.
- Envio: envio parado por 60 segundos é cortado, e nada fica guardado.
- Resposta lida pelo programa: até 64 KB (65536 bytes). Pedido enviado pelo programa: até 4 KB (4096 bytes).
- Versões guardadas por projeto: as 10 mais recentes, mais a atual, mais as de conflito ainda não resolvido, mais a versão base de toda sessão válida. As mais antigas deixam de estar disponíveis (404 `versao`).
- Códigos pendentes por usuário: no máximo 5 ao mesmo tempo.

## Repetição e choque

- **Devolução.** A identidade do envio é a `id_gravacao` que o programa gera a cada gravação. Mesma `id_gravacao` e mesmo sha256 já guardados no projeto: `ja_guardada`, sem versão nova. Não precisa de chave de operação separada.
- **Troca.** Não se repete: o código vale uma vez. Se a resposta se perder, a pessoa clica no botão de novo.
- **Arquivo e estado.** Só leitura. Podem ser repetidos sem efeito.
- A conferência do estado e a gravação de uma devolução são uma operação só: nada pode entrar no meio.
- **Choque entre duas pessoas.** Quando a versão enviada não foi feita sobre a atual, a versão é guardada e fica como conflito. A atual não muda sozinha, e a pessoa decide pela tela.
- **Desenho de outro projeto.** A devolução pelo protocolo recusa com 409 `outro_projeto` quando o `id_projeto` do arquivo é diferente do que o projeto já tem. Trocar o desenho de um projeto por outro é uma decisão da tela do marceneiro.app, com pergunta de confirmação. Confirmada a troca, a versão nova vira a atual, e as anteriores ficam guardadas.

## Versão do protocolo

- `v1` no link, `/v1/` no caminho, `X-Axiordos-Protocolo: 1` no cabeçalho e `"protocolo":1` na troca.
- Campo novo e opcional em JSON não muda a versão. Os dois lados ignoram campo desconhecido.
- Mudança que quebra o contrato vira `v2`. O servidor atende as duas versões por um tempo.

## Ameaças e defesas

Resumo do que o contrato garante. Cada linha depende das regras acima.

| Ameaça | Defesa |
|---|---|
| Site malicioso chama o link do Axiordos | O link só carrega servidor e código. O programa pede confirmação antes de falar com servidor não aprovado. Nenhuma ação grava, apaga ou envia só pelo link |
| Servidor falso aprovado pela pessoa | Ele só entrega um arquivo, lido com os limites de sempre. Cada sessão é usada só com o servidor que a emitiu. Enviar manda só aquele projeto, para o servidor de onde ele veio |
| Redirecionamento | O programa não segue nenhum 3xx. O servidor nunca redireciona nessas rotas |
| Link vazado em histórico ou log | O código vale 120 segundos e uma vez, e vai por POST no corpo. A sessão nunca vai em URL. O programa não escreve o link em lugar nenhum |
| Outro site usa o código | Rotas recusam pedido com `Origin` e exigem o cabeçalho próprio. Não há CORS |
| Adivinhar código ou sessão | 32 bytes aleatórios; limite de tentativas por endereço; mesma resposta para "não existe", "venceu" e "revogado" |
| Arquivo hostil para o programa | Tamanho anunciado e teto de 400 MB (419430400 bytes); sha256; nada é extraído para o disco; o arquivo só ganha o nome final depois de abrir com sucesso |
| Arquivo hostil para o servidor | O servidor só lê o manifesto, com teto; nunca abre o desenho |
| Texto do servidor em caminho de arquivo | Nenhum: servidor e código do projeto passam por lista de caracteres permitidos; o nome do arquivo é fixo |
| Permissão por perfil | Conferida no servidor a cada pedido com sessão. Troca de senha ou perfil derruba as sessões do usuário |
| Injeção pela linha de comando | O programa aceita o link só como único argumento e só com os caracteres da seção "O link" |
| Sessão roubada do computador | Guardada protegida para o usuário; a sessão só serve àquele projeto; pode ser encerrada pela tela |
| Credencial do Windows enviada ao servidor | O programa não envia credencial automática do sistema nem cookie |
| Endereço local como alvo (`127.0.0.1:<porta>`) | Exige aprovação da pessoa ("este computador, porta N"). O pedido tem caminho e corpo fixos |
| Envio repetido ou cortado | `id_gravacao` mais sha256; pedaço recebido é apagado; nada vira versão sem conferência |

Não entra, de propósito: uma prova extra de que quem troca o código é o mesmo programa que recebeu o clique. Quem consegue ler a linha de comando do programa já está dentro do computador da pessoa.

## Exemplos

Pasta `crates/ligacao/tests/dados/protocolo-v1/`, com valores inventados (`exemplo.marceneiro.app`, "Marcenaria Exemplo", "Cliente Exemplo", "Rua das Amostras, 100"):

- `troca-pedido.json`, `troca-resposta.json`, `troca-resposta-sem-desenho.json`: a troca, com e sem desenho.
- `estado-resposta.json`, `estado-resposta-sem-desenho.json`: o estado do projeto.
- `devolucao-guardada.json`, `devolucao-ja-guardada.json`, `devolucao-ja-guardada-nao-atual.json`, `devolucao-conflito.json`: as situações da devolução. A `ja-guardada-nao-atual` é a resposta repetida de um `conflito` que se perdeu: `versao` diferente de `versao_atual`.
- `encerrar-resposta.json`: o encerramento.
- `erros.json`: um corpo de erro por código da tabela, com o status HTTP esperado.
- `links.json`: links aceitos (com servidor e endereço montado) e recusados (com o motivo: nome do caso do erro, em snake_case, com `servidor:` na frente quando vem do endereço do servidor). A ordem das conferências é: esquema, versão, tamanho, caracteres, forma, servidor, código; a primeira que falha dá o motivo.

Os arquivos são copiados byte a byte entre os repositórios, mas um JSON se compara por valor: ordem dos campos e espaços não importam. Os testes do pacote `ligacao` leem esses arquivos e conferem que cada tipo gravado de volta dá o mesmo JSON.
