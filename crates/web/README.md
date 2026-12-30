# Axiordos Arq no iPad (`crates/web`)

PWA que abre um `.axarq` no iPad e mostra o resumo e a planta do primeiro nível. As telas são
Leptos (Rust, CSR); o núcleo é o `arquivo` e o `cad2d` do workspace. Os projetos são gravados no OPFS do aparelho (ver "Armazenamento no iPad").

## Compilar, servir e testar

```sh
# Ferramenta (não é dependência do projeto): uma vez só
cargo install trunk --locked

# Build de produção em crates/web (gera dist/, que não entra no git)
cd crates/web
trunk build --release

# Testes da lógica (rodam no Linux, sem navegador)
cargo test -p web            # na raiz do repositório
node crates/web/testes/sw.mjs # lógica do service worker (sem navegador), na raiz do repositório

# Servir dist/ e testar no navegador (Chromium do Playwright já instalado; não rode `playwright install`)
NODE_PATH=/opt/node-tools/node_modules node testes/abrir.mjs
```

O teste do navegador envia `crates/arquivo/tests/dados/exemplo-v22.axarq`, confere o resumo, a
planta, a recusa de arquivo inválido e de arquivo grande demais, o console e o service worker. Também
confere o modo sem internet (primeira visita, depois offline) e a troca de cache quando o build muda.
A captura vai para `/tmp`; para gravar na pasta do projeto, passe `AXIORDOS_CAPTURAS=/caminho`.

A vista 3D (aba "3D") é testada com WebGPU por software. As flags do Chromium estão em `ARGS_WEBGPU`
no teste: com `--use-angle=swiftshader` o dispositivo é perdido logo depois do primeiro quadro (também
numa página mínima, sem o programa); com o SwiftShader pelo Vulkan (`--use-angle=vulkan`) ele se mantém.
O teste confere o desenho (não vazio), a órbita, o pinça, o "Ajustar", a perda da placa com o "Tentar de
novo" e a mensagem sem WebGPU (apaga `navigator.gpu`). A vista usa a obra com móveis
(`testes/dados/obra-com-moveis.axarq`) e confere que os móveis aparecem comparando com a mesma obra sem
móveis. Também confere que cada dispositivo de GPU é destruído ao sair da aba (motivo `destroyed`), que a
órbita volta igual ao reabrir a aba, a altura da área 3D (500 px ou mais no iPad) e a mensagem com o
adaptador nulo. Também mede a memória do wasm antes e depois da 3D. Em caso de falha, a captura vai para
`target/falha-web.png`.

As fixtures `testes/dados/obra-*.axarq` são geradas pelo motor (`editor::exemplo::projeto_de_exemplo_com_obra`)
com `cargo test -p editor --test fixture_web -- --ignored`. A `testes/dados/parede-do-windows.axarq` (balcão em L, um balcão com divisória que não cabe e um balcão simples com bancada e 1 prateleira regulável) sai de `cargo test -p croqui_movel --test fixture_web -- --ignored`.

Perfil do build do PWA: `[profile.web-release]` no `Cargo.toml` da raiz (LTO, `codegen-units = 1`,
`opt-level = "z"`), ligado pelo `data-cargo-profile` no `index.html`. O app desktop não usa esse perfil.

## Offline e atualização (service worker)

- `Trunk.toml` tem um gancho `post_build` que roda `gerar-sw.sh`. Ele escreve no `sw.js` do build a
  versão do cache (hash do conteúdo do build) e a lista de todos os arquivos (com os nomes que levam
  hash, como o `.wasm` e o `.js`). Sem isso, o `.wasm` e o `.js` não entrariam no cache na primeira
  visita.
- `install` pré-carrega o build inteiro; `activate` apaga os caches de outras versões. Um build novo
  troca o cache por inteiro.
- Troca imediata: o service worker novo assume logo (`skipWaiting` e `clients.claim`). A aba aberta
  continua com o código que já carregou, e o projeto em memória não se perde; a próxima carga usa o
  build novo. Escolha feita para o caso de só haver memória; quando o projeto for gravado (c3), revisar.
- Navegação sem internet responde com o `index.html` da mesma versão de cache. Navegação nunca entra
  no cache, então uma página de outro build não se mistura.
- `Trunk.toml` tem `public_url = "./"`: o build também roda numa subpasta do servidor (por exemplo `/arq/`).

## Limites ao abrir no iPad

`src/abrir.rs`, constante `LIMITES_IPAD`: 256 MiB descompactados no total, 64 MiB por recurso,
32 MiB por JSON e 64 MiB de JSON no total. Com isso, o maior arquivo aceito (`max_arquivo` do
`arquivo`) fica em torno de 286 MiB. O tamanho do arquivo é conferido por `File.size()` antes de ler,
e a tela mostra "Arquivo grande demais para abrir neste aparelho (N MB)". Se um pânico acontecer, a página
mostra "Ocorreu um erro interno. Recarregue a página." em vez de ficar em "Abrindo o projeto…".

## Armazenamento no iPad (OPFS, T0-c3)

Os projetos ficam no OPFS (`navigator.storage.getDirectory()`), guardados pelo `opfs-worker.js`.
A thread da página não toca no OPFS; ela conversa com o worker por mensagens.

- **Espelho por projeto:** a página só tem em memória (`ArmazenamentoMemoria`, em `src/guarda.rs`) os
  projetos que esta aba tem em posse. Os outros aparecem só na lista (`listar`).
- **Posse:** ao abrir ou apagar um projeto, a aba pede a posse (`posse`) ao worker, que guarda um lock
  por projeto (lock de sessão, em memória do worker). Com a posse, a aba carrega os arquivos no espelho.
  Sem a posse, o projeto abre só para leitura, com o aviso "aberto em outra janela". A espera pelo lock
  mostra a tela ocupada; o prazo é de 60 s. Se a posse falha depois de concedida, o worker solta o lock no
  `catch`, e a tela solta de novo ao receber o erro.
- **Fila:** cada alteração vira uma operação numerada, na ordem. "Guardando…" aparece quando a operação
  entra na fila, não quando o worker responde. A fila para na **primeira falha**: as operações seguintes são
  enviadas, e o worker as recusa, então o disco fica num prefixo das operações. A tela mostra "Não foi
  possível guardar neste aparelho", com "Exportar agora" (monta o `.axarq` do projeto em memória, com as
  alterações feitas) e "Recarregar". Recarregar é o único jeito de voltar a gravar nesta aba. Com a gravação
  parada e alterações só na memória, "Recarregar" pede confirmação na própria tela, com um "Exportar"
  por projeto que tem alteração só na memória. "Projetos" vai à lista sem perguntar: a alteração fica na aba
  e volta com ela (ver "Vários projetos abertos").
- **Gravação atômica:** cada arquivo (o `.axarq` e o diário) é escrito em `<nome>.tmp` e depois trocado pelo
  `move()`. Se o `move` falhar, o worker confere que o `.tmp` ainda existe (se não existe, o `move` já trocou
  e nada é apagado), apaga o destino e tenta de novo. Se o segundo `move` também falhar, o `.tmp` fica com o
  conteúdo novo inteiro. Se o `move` não existir no navegador, a escrita vai direto no arquivo definitivo.
  Um `.tmp` que já tem exatamente os bytes pedidos (uma troca que parou antes do `move`) não é reescrito: a troca
  segue com ele, e assim a única cópia boa nunca é cortada. Se a leitura desse `.tmp` falha, a gravação dá erro e o
  `.tmp` fica como está (não é reescrito nem apagado). Se a escrita do `.tmp` falha, o `.tmp` cortado é
  apagado e o erro da escrita sai. Se o próprio apagar também falhar, o erro sai do mesmo jeito e o `.tmp` cortado
  pode ficar. Um app encerrado no meio da escrita também pode deixar um `.tmp` cortado. Enquanto o definitivo
  existe, a promoção não o toca; quando o definitivo falta, a próxima abertura promove o `.tmp`, e um arquivo
  cortado não abre. Esse caso não é tratado pelo código e fica em aberto. Um diário (`.recuperacao`) cuja promoção
  falha, com o definitivo faltando, não é tratado como ausente: a abertura diz o erro, e a página não cria um diário
  vazio por cima do temporário. Reabrir tenta a promoção de novo.
- **Abertura com reserva:** com a posse de escrita, cada `<arquivo>.tmp` cujo arquivo falta vira o arquivo
  (`move`) antes de ser lido, então o diário de uma troca interrompida aparece com os passos. Se o `.axarq`
  sumiu ou não abre e existe um `.axarq.tmp` íntegro, a abertura usa o temporário e avisa ("cópia de
  reserva"). Se o arquivo novo está no lugar, a troca é completada; se não, fica como estava. Logo antes do `move`
  a promoção confere de novo que o definitivo falta: se ele apareceu enquanto o temporário esperava, o temporário
  fica como está. Exportar pela
  lista também usa o temporário quando só ele existe.
- **Apagar:** remove o `.axarq`, o `.axarq.tmp`, o diário e as cópias `.recuperacao.*` do projeto.
- **Prazos (`src/prazo.rs`, decisão pura; `src/opfs.rs` só liga os fios):** o prazo de um pedido conta a
  partir de quando o worker o tira da fila (`comecou`), não da hora em que a página o envia. Enquanto o
  pedido espera na fila, a página manda `ping` a cada 5 s, e o worker responde `pong` na hora, fora da fila.
  O `ocupadoHaMs` do pong é o tempo acordado da operação atual: enquanto ela roda, um pulso de 1 s soma no
  máximo 2 s, então o tempo em que o iPad ficou suspenso não conta. Com `ocupadoHaMs` acima de 60 s, o pedido
  da fila falha com "parado há mais de um minuto; exporte o projeto". Sem pong: os 10 s contam do primeiro
  ping sem resposta (o pong zera a contagem), então um worker morto falha em 15 s com "não respondeu a
  tempo". Depois de começar, o prazo é o do pedido: 10 s na carga inicial, 15 s nas demais, 60 s na posse.
  Um tique do relógio da página que chega mais de 10 s depois do anterior (o iPad suspenso), ou um relógio
  que voltou, recomeça a contagem do ping e do prazo, sem falhar nada. Pedido curto (menos de 5 s) não manda
  ping.
  Um prazo vencido ou um pong de parada só falha aquele pedido (uma leitura da lista, por exemplo): não para
  a gravação e não marca o armazenamento como parado. A resposta atrasada de um pedido já vencido é ignorada.
  Só a falha de uma gravação, ou a morte do worker avisada pelo `onerror`, para a guarda.
- **Desistir de posse e reserva:** uma posse ou uma reserva que vence o prazo manda `{tipo:"desistir", id}`
  ao worker, fora da fila. Se o pedido ainda está na fila, ele não roda; se está rodando ou já terminou, o
  worker solta a posse que ESSE pedido pegou (a posse que a aba já tinha antes fica). Assim, uma posse atrasada
  não fica presa na aba, e outra aba consegue o projeto. Enquanto a posse promove temporários (o `move` de
  cada um, com `carregar`), o `desistir` não a solta: ela sai quando o último `move` acaba, e nenhuma
  outra aba ganha o projeto antes disso.
- **Pagehide:** não há tratamento de `pagehide` nem de `visibilitychange`. Se a aba for fechada com uma
  operação ainda na fila, essa última alteração pode se perder. O diário de recuperação cobre o caso
  de reabrir a aba.
- **Suporte no Safari:** `FileSystemHandle.move` e `createSyncAccessHandle` aparecem no MDN com suporte
  no Safari a partir da 15.2 (iOS e iPadOS). O `move` sobre destino existente está confirmado no código-fonte e no
  teste do WebKit (LayoutTests/storage/filesystemaccess/resources/handle-move.js); falta o aparelho real. Por isso o
  caminho de falha (apagar o destino e tentar de novo) está implementado.
  No Safari a assinatura é `move(pasta, nome)`, os dois obrigatórios (com só o nome: "Not enough arguments"); o
  worker chama sempre por `renomear`, e o teste imita a assinatura do WebKit no worker servido (`IMITACAO_WEBKIT` em `testes/opfs.mjs`).
- **Worker velho no cache:** o worker é pedido como `opfs-worker.js?v=<hash>` (FNV-1a de 64 bits do arquivo, em `src/opfs.rs`),
  então uma versão nova não pega a velha. O `sw.js` procura a URL exata, depois a rede; só sem rede cai na busca sem `?v=`.
  Se a rede cai entre o `.wasm` e o worker, na primeira abertura de uma versão nova, a página pode receber o worker da
  versão anterior; recarregar com internet resolve.
- **Nome com acento:** o Safari lista "ó" como "o" + acento (NFD). O worker dá aos nomes a forma NFC (a que o app grava) ao
  listar e ao comparar, e a página normaliza o nome escolhido e o digitado em "Novo projeto" antes de virar nome base.
  O teste imita o NFD no worker servido (`IMITACAO_NFD` em `testes/opfs.mjs`).
- **Escrita curta:** se o aparelho grava menos bytes que o total (sem espaço), a gravação dá erro e a troca não acontece:
  o `.axarq` antigo fica inteiro. O `.tmp` cortado é apagado (ver "Gravação atômica"), e o
  definitivo antigo não é tocado. No diário, o `acrescentar` desfaz o pedaço
  (trunca ao tamanho de antes).
- **Chamadas do sync access handle:** `truncate`, `getSize`, `flush` e `close` são aguardados (Safari antigo devolve promessa).
- **Pasta do OPFS:** `pastaDoProjeto` pede a pasta a cada operação e não guarda a promessa: uma falha não fica presa, e o
  Safari pode ter fechado o handle com o app em segundo plano.
- **Testes de falha:** o worker aceita mensagens `{tipo: "teste", ...}` (atraso, falha forçada de
  operação, de `move` ou da posse, falha forçada da reserva `falharReserva`, atraso da promoção de
  temporários `atrasoPromocaoMs`, falha da pasta `falharPasta`, escrita curta `escritaCurta`, leitura recusada `falharLeitura`, morrer, operação presa `prenderProxima`, limite de operação parada
  `limiteOcupadoMs`, salto do relógio `saltarRelogioMs`). Elas só valem quando enviadas explicitamente. O teste do navegador instala o gancho com
  `addInitScript`; o app de produção não envia essas mensagens. `limiteOcupadoMs` só faz o pong trazer
  `limiteMs`; sem ela, o limite é o padrão de 60 s.

**Pendências conhecidas (limites do armazenamento, ainda sem correção):**

- **Morte silenciosa do worker com gravação pendente:** os prazos acima avisam quando um pedido espera e o
  worker não responde (o fechar da aba, por exemplo). Uma gravação pendente, sem nenhum pedido em espera, só
  aparece na próxima ação que espera o aparelho. Por isso o rodapé pode ficar em "Guardando…" até lá.
- **Pedido que espera uma gravação longa:** o prazo do pedido só começa quando o worker o tira da fila, e
  enquanto ele espera a página pergunta ao worker com `ping`. Por isso uma gravação grande na frente não faz
  o pedido vencer sem começar. O que ainda falha: (a) uma operação que trava de verdade por mais de um
  minuto falha os pedidos que esperam (a gravação continua); (b) uma posse que carrega um projeto muito grande
  e leva mais de 60 s depois de começar vence o prazo; (c) os tempos (suspensão, pings, relógio) foram testados
  só no Chromium, com mensagens de teste, e não no iPad real; (d) `write` e `flush` são síncronos e seguram o
  worker: enquanto um deles bloqueia, o pong não sai. Um bloqueio de mais de 10 s depois do primeiro ping dá o
  aviso "o armazenamento não respondeu a tempo" com o worker vivo (só ocupado numa gravação): o pedido que
  espera falha, e a gravação continua.
- **Carga com cópias:** a posse traz também os bytes das cópias `.recuperacao.*` e do temporário, que o diário
  só precisa pelo nome; o envio copia os bytes para o `postMessage` sem transferir o buffer. Próximo passo:
  carregar só os nomes dessas cópias e transferir o buffer.
- **`move` sobre destino existente no iPad real:** não confirmado (ver "Suporte no Safari"). Teste no aparelho:
  salvar duas vezes seguidas, recarregar e conferir o último salvo.
- **Aba privada:** o Safari não tem OPFS na navegação privada: `getDirectory()` rejeita com
  `UnknownError`. A tela pede para abrir o endereço numa aba normal; não há nova tentativa, porque o
  resultado seria o mesmo.

Teste do navegador do armazenamento: `NODE_PATH=/opt/node-tools/node_modules node testes/opfs.mjs`.

Teste do navegador da tela do iPad fora do croqui (Planta, 3D, "Mais", lista e recuperação):
`NODE_PATH=/opt/node-tools/node_modules node testes/ipad.mjs`.
A parede de frente no iPad (barra do lado, zoom, "Mais", tipos de ponto e saídas) tem o `testes/parede-ipad.mjs`, e as
regras dela, com medidas e móveis, o `testes/parede.mjs`.

## Vários projetos abertos

- **Importar vários:** o botão aceita vários `.axarq`. Eles entram um depois do outro, na ordem da escolha; uma
  falha não para os seguintes. No fim, um aviso: a contagem, uma linha por nome trocado ("já existia: guardado
  como …") e uma por falha (com `role="alert"`). "Abrir" (ou "Abrir os N") abre os recém-importados em abas.
  Enquanto importa, "Guardando N de M…". Um nome com aba aberta nesta página não é escolhido.
- **Faixa "Projetos abertos":** dentro do cabeçalho, ao lado de "Projetos" e do botão "Abrir…". O título some
  da vista (fica para o leitor de tela). "•" se há alteração não salva ou ainda não confirmada pelo aparelho;
  "×" fecha. Trocar de aba ou ir a "Projetos" não fecha nada e não solta a posse. Cada aba guarda a sua vista
  (planta, zoom, 3D, órbita) e o rascunho do nome. A cena 3D é solta quando a aba sai da frente.
  No celular (até 600 px), com a faixa aberta, ela ocupa uma linha inteira abaixo de "Abrir…" (à direita) e rola
  na horizontal; o nome da aba corta com reticências em 9em, e o " •" de alteração não salva fica de fora do corte
  (nome e "•" são dois `<span>` dentro do botão). Ao trocar de aba, ou quando a faixa muda de largura (renomear sem
  salvar acrescenta o "•"), a faixa rola só o necessário para a aba atual ficar inteira à vista (`rolar_ate_a_frente`
  em `src/tela/faixa.rs`). A regra da faixa no `@media` usa `:has()`: sem ele, a barra fica como antes. Testes: blocos
  14 a 17 de `testes/abas.mjs` (375, 393, 430 e 1180 px).
- **Fechar:** sem alteração, fecha depois de o aparelho confirmar o que a aba mandou (a aba fica em "Fechando…"
  enquanto espera; se a confirmação falha, segue aberta com o aviso). Com alteração, pergunta na tela: "Salvar e
  fechar", "Fechar sem salvar" ou "Cancelar". Com a gravação parada, "Exportar agora", "Fechar e perder" ou
  "Cancelar". Fechar solta a posse uma vez. Com a aba esperando o aparelho, o "×" não faz nada; uma alteração
  feita nessa espera faz a pergunta voltar. "Fechar sem salvar" volta à pergunta se o diário não está protegido
  ou se a alteração só existe na memória. Com a gravação parada, a aba de recuperação fecha na hora (não espera).
- **Fechar durante a abertura:** a aba sai da faixa, mas a base fica reservada até a posse voltar e ser solta
  (estágio `Cancelando` em `tela/abas.rs`). Abrir de novo nesse intervalo continua a mesma abertura, sem outra
  posse. "Apagar" fica recusado. Se a posse vence o prazo, a aba sai e a posse é solta na mesma hora (o `soltar`
  vai antes de qualquer pedido seguinte na fila do worker).
- **Gravação parada:** com alteração só na memória (não salva, ou que o aparelho não confirmou), o aviso forte
  traz um botão "Exportar" por projeto. Com um só, "Exportar agora". "Recarregar" pede confirmação se algum
  aberto tem alteração só na memória. Regra pura em `guarda::so_na_memoria`.
- **Abrir vários:** "Abrir os N" só traz a frente para o primeiro se a frente não mudou desde o toque. Uma
  abertura que termina depois não rouba a frente. As falhas e o teto vão num aviso só, no fim, com o nome do
  projeto ("Não foi possível abrir “sala”: …"). Enquanto abre, a lista fica desligada (`ocupado`): quem está na
  fila não se apaga nem se abre de novo por outro toque. Uma abertura que falha ou não cabe no teto devolve a
  frente à aba (ou à lista) de onde se tocou, não à vizinha; o próximo que couber toma a frente se a pessoa não
  mudou de aba. A recuperação também mostra o aviso da tela (por exemplo, o da importação).
- **Teto:** 5 projetos abertos e 300 MiB de memória estimada, pela conta de `src/abertos.rs` (função pura, com
  testes no Linux). Um projeto sozinho sempre abre. Acima do teto, o aviso diz qual fechar.
- **Mesmo projeto:** abrir um projeto já aberto nesta página só traz a aba para a frente; na lista ele mostra
  "Ir para o projeto" e "Apagar" fica desligado. `abrir_projeto`, `abrir_varios` e `apagar_projeto` conferem isso.
- **Testes:** `cargo test -p web` (módulos `abertos` e `guarda`) e, no navegador,
  `NODE_PATH=/opt/node-tools/node_modules node testes/abas.mjs` (com WebGPU por software, como o `abrir.mjs`).

## Croqui (T1, PR 5a)

- **Aba "Croqui":** a primeira aba do projeto (antes de "Planta" e "3D"). A folha é um `svg` com a planta por
  `<image>` (a mesma SVG do `cad2d`, com `gerar_planta`), grade de 10 mm a 5 m (só aparece quando cabe, 16 px
  ou mais) e a tinta do traço por cima. Câmera própria por aba: "Ajustar" enquadra o nível (8 x 6 m se vazio).
- **Caneta desenha; dedo navega.** A caneta (`pointerType` `pen`) desenha uma parede por traço; o dedo arrasta
  e pinça a câmera. Com a caneta encostada, o dedo que vier (a palma) não mexe na câmera, e a câmera volta ao
  que era se ele mexeu nos 100 ms antes. "Desenhar com o dedo" liga o dedo para desenhar (fica desligado
  sozinho quando a primeira caneta chega, a não ser que a pessoa o ligue à mão). Um toque curto não cria nada.
- **Espessura:** 90, 100, 120, 150, 200 ou 250 mm (padrão 150). O traço vira paredes pelo `criar_paredes` do
  `croqui`: tolerância de 4 px na tela (limitada a 5..100 mm) e encaixe de 18 px (15..300 mm).
- **Desfazer e refazer:** o histórico do projeto (`Historico` do `modelo`, 200 passos ou 16 MiB) e os botões
  com o nome do passo ("Refazer Desenhar parede"). Cada passo passa por `abas::editar`, que grava no diário
  antes de mudar a memória (regra do `aplicar`).
- **Recusa:** um traço que já existe como parede não cria nada e mostra o motivo na faixa `role="status"`
  (some em 6 s). Mesma faixa para o aviso de "Alteração feita, mas ainda não protegido".
- **Só leitura:** com o projeto aberto em outra janela deste aparelho, a folha mostra e navega, e desenhar mostra
  "Aberto em outra janela deste aparelho: só leitura.".
- **Projeto novo:** "Novo projeto" em `Inicio` pede o nome (padrão "Projeto novo"), cria e abre no Croqui.
- **Lógica pura** (sem `web_sys`, testada no Linux): `src/croqui_tela.rs` (câmera, tolerâncias, grade, máquina
  de gestos `Entrada`, níveis). A tela é `src/tela/folha.rs`; o estado por aba (câmera, nível, espessura,
  dedo) é `CroquiSinais` em `src/tela/abas.rs`.
- **Testes:** `cargo test -p web` (módulo `croqui_tela`) e, no navegador,
  `NODE_PATH=/opt/node-tools/node_modules node testes/croqui.mjs` (com WebGPU por software, como o `abas.mjs`).
  Confere o retângulo (4 paredes e 1 cômodo), a divisória, desfazer e refazer, o dedo e a palma, a recusa,
  planta e 3D, salvar e recuperar, duas abas, a outra janela só leitura, a folha com 500 px ou mais, e o
  traço numa obra do desktop. As capturas vão para `AXIORDOS_CAPTURAS`.

## Croqui (T1, PR 5b): cotas, medidas, aberturas e apagar

- **Cômodos:** cada cômodo leva o nome e a área (m², 2 casas, vírgula), escritos pela folha. A planta do `cad2d`
  (`EtiquetasDeComodo::SoAmbienteSemComodo`) escreve só o nome dos ambientes que não têm cômodo no nível.
- **Cotas na folha:** `croqui::medidas::medidas_da_planta` por nível. Ficam 26 px para dentro da parede, com o
  valor em 18 px (cadeado para a travada, "?" para a que pede conferir). Duas cotas se escondem quando os
  textos se cruzam, ou quando as linhas paralelas se sobrepõem; as perpendiculares que se cruzam nos cantos
  ficam (`cotas_se_cobrem` em `src/croqui_tela.rs`). Entre cotas que se cobrem, a travada ou a de conferir
  ganha da livre, mesmo mais curta (`CotaNaTela::importante`). Tocar a cota abre o painel "Corrigir medida".
  Uma cota para conferir não se corrige ali: o painel explica e oferece "Destravar" (e "Fechar").
- **Corrigir medida:** o painel tem o teclado próprio (ou o físico), "Travar esta medida" e os botões
  "Cancelar" e "Aplicar". `prever` e `definir` do `croqui` conferem a mudança; se ela mexe em móvel, o painel
  diz o que muda ("Voltar" e "Aplicar assim mesmo"). As outras medidas que mudaram aparecem em "Também mudou".
  Quem decide é o `croqui`: a tela só mostra.
- **Ferramentas:** Parede, Porta, Janela, Vão e Apagar (radiogroup). Porta, janela e vão são colocados por
  toque ou arraste sobre a parede; depois de criar uma, a ferramenta volta a Parede e o painel da abertura abre. Apagar
  pergunta antes só se algo sai junto (aberturas, pontos, móveis, vistas ou cômodos).
- **Parede nova:** dois botões na barra, "Espessura" e "Altura" (nome em cima, valor embaixo; `botoes_da_parede_nova`). Cada um abre o seu painel: as espessuras de `ESPESSURAS`, ou a altura, com "A do nível" e de 2400 a 3000 mm (`ALTURAS_DA_PAREDE_NOVA`).
- **Destaque:** as outras medidas que a correção mudou ficam marcadas (círculos `destaque-ponto`) por 6 s
  (`DESTAQUE_MS`), e a faixa diz quais ("Também mudou: ..."). Desfazer ou um novo ajuste limpa o destaque.
- **Estado de ferramenta e painel:** ficam na folha. Trocar de aba (Planta, 3D) zera a ferramenta para Parede
  e fecha o painel.
- **Situação de cada cota (P0):** `croqui::medidas::cotas_com_situacao` diz de onde vem o valor: conferida
  (travada), calculada (livre, mas as travas e os ângulos já a determinam), estimada (palpite do desenho, em
  cinza de linha cheia; parede solta também) ou conferir (trava que não casa mais). Sem nenhuma travada, a
  resposta sai direta, todas estimadas. O painel diz em palavras ("Ainda não conferida. Meça e confirme.",
  "Parede solta: a medida vale, mas não pode ser travada." (só eixo), "Esta medida vale, mas não pode ser travada
  aqui." (aresta que não se trava), "Calculada pelas medidas já conferidas.").
- **Contador e próxima medida (P0):** o botão "Faltam N medidas" no canto de baixo da folha conta as que faltam
  conferir: as estimadas que podem ser travadas e as trava "conferir". Com zero, "Nada a confirmar" (sobra parede
  solta) ou "Medidas conferidas". Confirmar uma com "Travar esta medida" abre a próxima (primeiro as do mesmo
  cômodo, depois as do vizinho); "Cancelar" para. "Aplicar" que chega até 500 ms depois de a próxima abrir
  sozinha não vale (toque duplo, Enter repetido, "Destravar", e o toque no contador). A câmera só muda se a cota
  não cabe ou se o painel cobriria o valor. Sem próxima, a faixa diz "Todas as medidas foram conferidas." (ou, com
  estimada que não se trava, a frase que explica por que ela fica cinza). Tocar no contador abre a primeira que
  falta; em só leitura, mostra o aviso.
- **Testes P0:** blocos "P0 ..." em `node testes/croqui.mjs`: estimada, calculada e contador; confirmar abre a
  próxima, e desfazer; toque duplo não confirma a próxima (e Enter segurado, e o segundo toque no contador);
  parede solta; sem travar não pula;
  corrigir travada ou parede solta não pula; dois cômodos; próxima fora da folha (deitada e em pé); contador
  (tamanho, lugar, teclado e só leitura). Os blocos anteriores ao P0 fecham a próxima com `fecharProximaMedida`.
- **Teste de aceitação em Rust:** `tests/croqui_pr5b.rs` monta uma sala em L pela API do `croqui`, grava,
  reabre com o `arquivo`, confere que a planta cotada do `cad2d` sai sem avisos e que a medida corrigida está
  no arquivo.
- **Testes:** `cargo test -p web` e, no navegador, `node testes/croqui.mjs` (blocos "T1 ...").
- **Dependência:** nenhuma nova. A feature `KeyboardEvent` do `web-sys` foi ligada (teclado físico no painel).

## Croqui (T1, PR 6b): gestos

- **Gestos na Parede:** ao soltar o traço, `croqui::gestos::reconhecer` decide o que ele é antes de criar
  parede. Traço vira parede (como antes). Arco sobre a parede vira porta, retângulo sobre a parede vira janela
  (`inserir` dentro de um `editar`, um passo de desfazer). Rabisco apaga: se cair sobre a porta ou janela, apaga
  só a abertura; se cair sobre a parede, apaga direto quando nada sai junto, e pergunta antes só quando algo sai
  junto (um cômodo, uma abertura, um móvel, uma vista), com "Cancelar", "Era parede" e "Apagar".
  Gesto que não cabe (ex.: arco de 900 mm num trecho de 800 mm livres) recusa com a frase do `croqui` e não muda
  nada. A faixa mostra o resultado ("Porta de 900 mm.", "Janela de 1200 mm.", "Porta apagada.").
- **Era parede:** botão de 44 px na faixa, por 6 s após o gesto. Um caminho só, para porta, janela e apagar: se o
  gesto deixou um passo, ele se desfaz (`desfazer`, nunca `refazer`), e o mesmo traço cria as paredes como um
  passo novo, com a tolerância e o encaixe do gesto. A faixa diz o motivo do `croqui` (ex.: "Traço curto demais",
  "Esse traço já existe como parede"); no apagar, antes disso, "Era parede: nada foi apagado."; e quando o gesto
  criou porta ou janela e nenhuma parede nasce, "Era parede: a abertura saiu." antes do motivo (a abertura já
  saiu, pelo passo que se desfez). Vale só enquanto a
  revisão e o nível são os do gesto (`era_parede_vale` em `src/croqui_tela.rs`). Também aparece na pergunta do
  Apagar, e na recusa de porta ou janela.
- **Ferramenta Porta:** com Porta, Janela ou Vão ligada, arrastar sobre a parede cria a abertura com a largura do traço.
- **Dica e ajuda:** a folha vazia diz "Arco na parede vira porta, retângulo vira janela, rabisco apaga." (texto em
  `TEXTO_DOS_GESTOS`). O botão "?" (44 px, "Como desenhar") abre o painel com quatro linhas e um desenho de
  64×40 px cada (traço, arco, retângulo, rabisco; `LINHAS_DA_AJUDA`).
- **Dedo:** com "Desenhar com o dedo" ligado, o dedo também faz gesto, do mesmo jeito que a caneta.
- **Barra:** `.croqui-barra` tem `gap: 4px` (era 6), e os botões têm padding de 9 px (Espessura e Altura usam 7 px; até 480 px de largura, 6 px nos botões e 5 px nesses dois). Com o "?" e "Salvar alterações", num projeto de um nível, a barra fica em uma linha
  no iPad na horizontal (1180×820); o celular usa a barra de baixo (`celular.rs`); no iPad em pé (820×1180), quebra em duas, como já era permitido.
- **Testes:** `cargo test -p web` (lógica pura de `src/croqui_tela.rs`, módulo `testes_de_gestos`) e, no
  navegador, `node testes/croqui.mjs` (blocos "PR6b ...").

## Parede vista de frente (P2a)

Tocar numa parede do croqui e apertar "Detalhar parede" (no painel) abre a vista de frente, como quem está dentro
do cômodo: a parede e os móveis, a corrente de cotas (com a largura), o pé-direito, a altura e o peitoril de cada
abertura, os pontos de instalação, e a miniatura da planta com a seta. Corrigir é o P2b: um toque numa cota, ou no
corpo de uma porta, janela ou vão, abre um painel (`src/tela/painel_da_parede.rs`; a decisão está em
`src/medir_parede.rs`) onde se digitam as medidas da trena, e "Confirmar" grava; o toque no pé-direito corrige o do
cômodo. Numa abertura, o painel se põe do lado oposto ao centro dela, e o miolo do painel (não a vista) rola para o
topo ao mostrar um erro ou um aviso. O toque no vazio da vista fecha o painel, mas não quando há algo digitado
nele: a medida digitada não se perde por um toque sem querer. Com o canto direito bloqueado (largura ainda
estimada), não há teclado: a medida se trava na planta. A porta e a janela desenhadas nascem "A DEFINIR", e a marca
só sai na vista, com todas as medidas tocadas. A vista troca com a folha em `ProjetoAberto` pelo `Detalhe` da aba
(sobrevive a trocar de aba). A câmera da vista é própria, e a da planta não muda. A câmera que a pessoa deixou na
parede volta se a vista for montada de novo (salvar, trocar de aba) e se apaga no "Ajustar", ao trocar de lado e ao
voltar à planta. "Desfazer" na vista não passa do topo do histórico que ela guardou ao abrir. Parede solta mede
pelo eixo (a faixa avisa), e a seta da miniatura nasce dentro do cômodo, até a parede vizinha. Regras de contagem e
de desenho: `src/elevacao_tela.rs` (sem `web_sys`, testado no Linux).

Marcar pontos (P3): "Marcar ponto" abre a grade com os tipos em três grupos; escolhido um, ele fica armado, e um
toque na parede, no x tocado, abre um ponto novo. A distância se confirma tocando ou digitando (só a distância do
toque é arredondada a 10 mm; a digitada vale como foi digitada); sem altura, o ponto nasce com "altura?". Tocar num ponto abre a correção (distância, altura, "Apagar", e "Desfazer"
traz de volta). No painel de um móvel, "Apagar" tira o móvel na hora se ele é simples e não tem bancada; senão, pergunta antes, com "Voltar" e "Apagar". O contador "Faltam N medidas nesta parede", no canto da vista, abre a primeira medida que falta.
Desarma pelo botão do tipo, por Esc sem painel, ao salvar, ao voltar à planta e ao trocar de aba.
Medida digitada e não confirmada (regras 11 a 15): "Salvar", um toque na parede, o contador e "Marcar ponto" não a
perdem e não salvam nem trocam o painel. Com painel aberto, a frase de recusa aparece dentro dele, no lugar do aviso;
sem painel, na faixa. Um toque numa cota da própria abertura leva o foco à linha dela, sem perder nada; no corpo dela
e no pé-direito, nada acontece. A frase some na próxima ação do painel e quando ele fecha. Com um tipo armado, todo toque dentro da parede vale como marcação; com medida digitada, ele é recusado, também sobre a cota da porta aberta. Código em
`src/ponto_da_parede.rs` (as contas) e `src/tela/painel_da_parede.rs` (a grade e o painel do ponto).

- **Testes:** `cargo test -p web`, e no navegador `NODE_PATH=/opt/node-tools/node_modules node testes/parede.mjs`
  (depois de `trunk build --release`). Os blocos de cota, espelho, desfazer, saiu do desenho, câmera, parede solta,
  gestos e layout ficam nele. A correção pelo painel (P2b) fica nos blocos 14 a 30b; a marcação de pontos (P3), nos
  blocos 31 a 39. A passagem da planta para a parede (P3) fica no bloco 40, com o relógio do quadro controlado (40a a
  40j, com a ida, a volta, o toque e a tecla no meio, e a palma); 40k mede a obra de 200 paredes com o relógio real
  e anota o intervalo entre `requestAnimationFrame` sem conferir tempo. Os blocos 3, 14 e 28 também rodam "(com
  movimento)", em que a passagem anima de verdade. `AXIORDOS_SO=40` roda só o bloco 40.

## Onde fica o quê

- `src/abrir.rs`: bytes do `.axarq` → projeto (`DocumentoLocal::importar` + `abrir` em memória), com os limites do iPad.
- `src/croqui_tela.rs`: o croqui (T1, PR 5a) sem `web_sys`: câmera, tolerâncias, grade, níveis e a máquina de gestos (caneta, dedo, palma). Função pura, testada no Linux.
- `src/resumo.rs`, `src/planta.rs`: números do projeto e planta em SVG (sem `web_sys`).
- `src/gesto.rs`: zoom e arrasto pelo toque (um dedo desloca, dois dedos pinçam).
- `src/orbita.rs`: giro, zoom e deslocamento da vista 3D pelo toque, e o tamanho do alvo do desenho (lógica pura, testada no Linux).
- `src/vista_3d.rs`: a vista 3D (T0-c2): o `vista3d` desenha com WebGPU numa textura e um passe copia para o `<canvas>`. Só no alvo do navegador (wasm). A cena é leve: chapas e obra, sem decorações importadas, sombreado com arestas (sem Realista nem luz indireta).
- `src/relogio.rs`: relógio do navegador (`Date.now()`, `performance.now()`).
- `src/abertos.rs`: as regras das abas (ordem, quem fica na frente ao fechar, nome repetido, teto de quantidade e de memória). Função pura.
- `src/tela/folha.rs`: a folha do croqui (svg, pointer events, dica e faixa de avisos). `src/tela/barra.rs`: a barra dela (nível, ferramentas, desfazer, refazer, salvar). `src/tela/celular.rs`: quando a janela é de celular (largura até 600 px, ou altura até 500 px numa tela de toque), a barra de baixo e o painel "Mais"; `src/tela/cabecalho.rs`: o cabeçalho (o de sempre e o de uma linha do celular); `src/tela/icones.rs`: os ícones em SVG. `src/tela/barra_da_parede.rs`: a barra da parede de frente (no celular, a de baixo, com "Marcar ponto", "Móvel", "Outro lado" e "Mais"; o cabeçalho pede Voltar, Desfazer, Refazer e Salvar à vista por `PedidoDaVista`). `testes/croqui.mjs`: o teste de navegador do croqui.
- `src/passagem.rs`: a passagem do croqui para a parede de frente, só a conta (sem tela e sem `web_sys`): as poses, os `d` dos traços, a `matrix` do piso (`texto_da_matriz`, com precisão para 50 m) e os toques que a camada engole. Testada no Linux.
- `src/tela/passagem.rs`: a camada da passagem sobre a folha (a ida e a volta): o relógio do quadro, as caixas medidas no DOM e os ouvintes da janela. `testes/parede.mjs`, bloco 40, é o teste de navegador dela.
- `src/tela/parede.rs`: a parede vista de frente (`VistaDaParede`: a barra, a câmera própria, o desenho, as cotas, os pontos e a miniatura). A caixa do móvel, por baixo das peças, é `src/tela/caixa_dos_moveis.rs`. `src/elevacao_tela.rs`: as contas dela (cotas, enquadramento, silhueta, desenho do `cad2d`). `src/ponto_da_parede.rs`: o painel de um ponto de instalação na vista (P3), sem tela. `testes/parede.mjs`: o teste de navegador da vista.
- `src/tela.rs`: as telas em Leptos (a lista, a importação, o projeto aberto, a recuperação). `src/tela/abas.rs`: os projetos abertos (estado, abrir, fechar, teto, confirmação do aparelho); `src/tela/faixa.rs`: a faixa e as perguntas de fechar e exportar.
- `index.html`: casca, CSS, meta viewport do iPad, registro do service worker.
- `sw.js`: service worker. O bloco entre os marcadores `@@BUILD` é reescrito pelo gancho.
- `Trunk.toml` e `gerar-sw.sh`: configuração do trunk e o gancho que gera a lista e a versão.
- `manifest.webmanifest`, `icones/`: instalação na tela inicial. Os ícones saem do desenho da marca
  em `crates/app/icones/marca/`.
