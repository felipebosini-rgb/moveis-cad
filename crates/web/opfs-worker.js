// Ponte com o armazenamento privado do navegador (OPFS) para o PWA do iPad (T0-c3).
//
// Roda num Web Worker: só ali existe `createSyncAccessHandle` (no Safari, desde 15.2). A página
// mantém um espelho em memória (crates/web/src/guarda.rs) só dos projetos que tem em posse, e manda
// cada gravação para cá, em ordem. Este worker aplica as operações UMA A UMA (uma fila de promessas)
// e responde com o número de cada uma, para a página saber o que já está no aparelho.
//
// Mensagens que chegam da página (as que têm `id` recebem resposta com o mesmo `id`):
//   {tipo:"listar", id}                       -> {tipo:"listado", id, arquivos:[{nome, data}]}
//   {tipo:"posse", id, base, carregar}        -> {tipo:"posse", id, ok, arquivos:[{nome, data, bytes?}], promovidos}
//                                                ok: esta aba ganhou o projeto (Web Locks). Com carregar,
//                                                os bytes dos arquivos do projeto vêm junto (lidos agora,
//                                                depois da posse). Sem posse, a lista vem e ok é false.
//                                                promovidos: os nomes que viraram o definitivo (temporário).
//   {tipo:"reservar", id, candidatos:[...]}   -> {tipo:"reservado", id, base}  (base null se nenhum livre)
//                                                Escolhe o primeiro nome sem arquivos no OPFS (sem
//                                                diferenciar maiúsculas) e pega a posse dele.
//   {tipo:"ler", id, nome}                    -> {tipo:"lido", id, bytes}  (bytes null se não existe)
//   {tipo:"sincronizar", id}                  -> {tipo:"sincronizado", id, quebrada}
//                                                Responde depois de todas as operações anteriores.
//   {tipo:"soltar", base}                     solta a posse do projeto (depois das operações pendentes)
//   {tipo:"op", n, operacao, nome, bytes}     -> {tipo:"feito", n}  ou  {tipo:"erro", n, mensagem}
//                                                operacao: "gravar" (tudo-ou-nada), "acrescentar" (no
//                                                fim), "apagar" (inexistente não é erro).
//   Depois da primeira falha, toda operação seguinte vem como {tipo:"recusada", n}: o disco fica
//   num prefixo das operações, e a página não aceita mais gravações até ser recarregada.
//   Falha num pedido com `id` volta como {tipo:"falha", id, mensagem}.
//   Ao tirar da fila um pedido com `id` (listar, posse, reservar, ler, sincronizar), o worker manda
//   {tipo:"comecou", id} antes de executá-lo. É daí que o prazo do pedido passa a contar (ver
//   crates/web/src/prazo.rs). As operações numeradas (`op`, com `n`) não recebem `comecou`.
//   {tipo:"ping", id}                         -> {tipo:"pong", id, ocupadoHaMs}  NA HORA, fora da fila.
//                                                ocupadoHaMs: tempo acordado da operação atual (0 se
//                                                parada). Enquanto ela roda, um pulso de 1 s soma o tempo
//                                                desde o pulso anterior, no máximo 2 s por pulso: o tempo
//                                                em que o iPad ficou suspenso não conta como parado. O ping
//                                                soma o que falta desde o último pulso, do mesmo jeito. A
//                                                página manda ping a cada 5 s enquanto o pedido espera na
//                                                fila; sem pong em 10 s desde o primeiro ping sem resposta,
//                                                o worker está morto.
//   {tipo:"desistir", id}                     NA HORA, fora da fila: a página desistiu do pedido `id` (prazo
//                                                vencido em `posse` ou `reservar`). Se o pedido ainda está na
//                                                fila, não roda e não responde. Se está rodando ou já terminou,
//                                                solta a posse que ESSE pedido obteve; a posse que já existia
//                                                antes dele fica. Nenhuma resposta. Enquanto uma posse promove
//                                                temporários (ver `promoverTemporarios`), o desistir não solta a
//                                                posse: ela sai quando o último `move` acaba, e a posse não é
//                                                solta no meio dele (outra aba escreveria antes da troca).
//
// Mensagem de teste (só a página de teste a manda, nunca a casca): {tipo:"teste", atrasoMs,
// atrasoPosseMs, atrasoPromocaoMs, falharProxima, falharMove, falharPosse, falharReserva, falharPasta,
// escritaCurta, falharLeitura, morrer, prenderProxima, limiteOcupadoMs, saltarRelogioMs}. falharLeitura: as próximas
// n chamadas de `lerArquivo` falham (uma leitura de arquivo que não pôde ser lida, sem ser "não existe"). falharPasta: as próximas n vezes que
// a pasta do OPFS é pedida, ela falha (uma só operação cada). escritaCurta: as próximas n escritas gravam só metade. Sem ela, nada disto acontece. atrasoPosseMs segura a
// posse com o lock já pego (a outra aba vê o projeto como só leitura até lá). atrasoPromocaoMs segura cada
// `move` de promoção de temporário, com a posse já pega. falharReserva faz a reserva falhar depois de pegar
// a trava do candidato. prenderProxima: a próxima mensagem da fila nunca termina
// (operação presa). limiteOcupadoMs: troca o limite de operação parada por um menor; só então o pong traz
// `limiteMs`, que a página usa no lugar do padrão. saltarRelogioMs: soma N ms ao relógio do worker, como
// se o iPad tivesse dormido N ms (o salto não conta como operação parada).
//
// Os arquivos ficam em <origem>/projetos/. Um projeto são os arquivos `<base>.axarq`,
// `<base>.recuperacao...` e os temporários `<arquivo>.tmp` de uma troca (do `.axarq` e do diário).
// Com a posse de escrita e `carregar`, um temporário cujo definitivo falta vira o definitivo antes
// de qualquer leitura (ver `promoverTemporarios`).
"use strict";

const PASTA = "projetos";
const SUFIXO_TEMPORARIO = ".tmp";
const TENTATIVAS_DE_LEITURA = 3;

let filaDeOperacoes = Promise.resolve();
// Posses desta aba: chave (base em minúsculas) -> { liberar: função que solta o lock do projeto,
// obtidaPor: o `id` do pedido que o pegou }.
const posses = new Map();
// Pedidos com `id` que chegaram e ainda não terminaram (na fila ou rodando), e os que a página desistiu
// (`desistir`). Um pedido sai dos dois quando termina ou é pulado: as listas não crescem sem fim.
const pendentes = new Set();
const desistidos = new Set();
// Projetos que este worker soltou há pouco: o navegador pode demorar a liberar o lock.
const recemSoltadas = new Set();
// Depois da primeira falha de gravação, o disco fica num prefixo das operações.
let quebrada = false;
// Só para os testes do navegador (ver o cabeçalho): desligadas por padrão.
const teste = {
  atrasoMs: 0,
  atrasoPosseMs: 0,
  atrasoPromocaoMs: 0,
  falharProxima: 0,
  falharMove: 0,
  falharPosse: 0,
  falharReserva: 0,
  falharPasta: 0,
  escritaCurta: 0,
  falharLeitura: 0,
  prenderProxima: 0,
  limiteOcupadoMs: 0,
  saltoRelogioMs: 0,
};
// O pedido (`id`) cuja posse está promovendo temporários agora, ou null. Enquanto isso, `desistir` não solta a
// posse dele: o `move` precisa acabar com ela (ver `desistir`).
let promovendo = null;
// A operação da fila atual, ou null se a fila está parada: `acumulado` é o tempo acordado dela (ms), `ultimo`
// é o instante da última soma, e `pulso` é o relógio de 1 s que soma (ver `somarOcupado`).
let ocupado = null;
const PULSO_OCUPADO_MS = 1_000;
const TETO_POR_PULSO_MS = 2_000;

function esperar(ms) {
  return new Promise((ok) => setTimeout(ok, ms));
}

function textoDo(erro) {
  return String((erro && erro.message) || erro);
}

// A pasta é pedida a cada chamada: uma falha não fica guardada (a próxima operação tenta de novo), e o Safari
// fecha o handle com o app em segundo plano.
function pastaDoProjeto() {
  return navigator.storage.getDirectory().then((raiz) => {
    if (teste.falharPasta > 0) {
      teste.falharPasta -= 1;
      throw new Error("pasta recusada pelo teste");
    }
    return raiz.getDirectoryHandle(PASTA, { create: true });
  });
}

function ignorarSeAusente(erro) {
  if (erro && erro.name === "NotFoundError") return;
  throw erro;
}

// `true` se o arquivo `nome` é do projeto `base` (o .axarq, o diário e as cópias dele).
function ehDoProjeto(base, nome) {
  return nome === base + ".axarq" || nome.startsWith(base + ".");
}

// A chave de um nome: NFC e minúsculas (o Safari guarda o acento decomposto; o app usa a letra única).
function chaveDe(base) {
  return base.normalize("NFC").toLowerCase();
}

// Lê o arquivo inteiro. `null` se ele não existe. Tenta de novo algumas vezes: um sync access
// handle aberto por outra operação pode fazer a leitura recusar por um instante.
async function lerArquivo(dir, nome) {
  if (teste.falharLeitura > 0) {
    teste.falharLeitura -= 1;
    throw new Error("leitura recusada pelo teste");
  }
  let erro = null;
  for (let tentativa = 0; tentativa < TENTATIVAS_DE_LEITURA; tentativa++) {
    try {
      const arquivo = await (await dir.getFileHandle(nome)).getFile();
      return { bytes: await arquivo.arrayBuffer(), data: arquivo.lastModified };
    } catch (e) {
      if (e && e.name === "NotFoundError") return null;
      erro = e;
      await esperar(50);
    }
  }
  throw erro;
}

// A data (ms) da última gravação do arquivo; 0 se não dá para ler.
async function dataDe(dir, nome) {
  try {
    return (await (await dir.getFileHandle(nome)).getFile()).lastModified;
  } catch (_) {
    return 0;
  }
}

// Escreve `bytes` no acesso a partir de `at` e confere que entrou tudo. Se o aparelho grava menos (sem espaço),
// o erro sai aqui, antes de qualquer troca. A mensagem de teste `escritaCurta: n` faz as próximas n escritas
// gravarem só metade.
function escreverTudo(acesso, bytes, at) {
  const todos = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  let parte = todos;
  if (teste.escritaCurta > 0) {
    teste.escritaCurta -= 1;
    parte = todos.subarray(0, Math.floor(todos.byteLength / 2));
  }
  const gravados = acesso.write(parte, { at });
  if (gravados !== todos.byteLength) throw new Error("o aparelho gravou só uma parte (sem espaço?)");
}

// Escreve os bytes inteiros no handle e fecha. O sync access handle só existe enquanto está aberto;
// `close()` é o que libera o arquivo para o próximo passo.
async function escreverInteiro(handle, bytes) {
  const acesso = await handle.createSyncAccessHandle();
  try {
    await acesso.truncate(0);
    escreverTudo(acesso, bytes, 0);
    await acesso.flush();
  } finally {
    await acesso.close();
  }
}

// `true` se o arquivo `nome` existe na pasta.
async function existe(dir, nome) {
  try {
    await dir.getFileHandle(nome);
    return true;
  } catch (erro) {
    if (erro && erro.name === "NotFoundError") return false;
    throw erro;
  }
}

// Dá ao handle o nome `nome`, na pasta `dir`. O Safari exige a pasta: `move(pasta, nome)`; com só o nome,
// rejeita com "Not enough arguments". Toda troca de nome passa por aqui.
async function renomear(dir, handle, nome) {
  await handle.move(dir, nome);
}

// A mensagem de teste `falharMove` faz a próxima troca (`trocar`, ou a promoção de temporários) recusar o move.
function falharMoveDeTeste() {
  if (teste.falharMove > 0) {
    teste.falharMove -= 1;
    throw new Error("move recusado pelo teste");
  }
}

// Troca o temporário pelo definitivo (`move`, que substitui o arquivo). Se o `move` recusar, apaga o
// definitivo e tenta de novo: o temporário já tem o conteúdo novo inteiro (na abertura, a página usa
// esse temporário se o definitivo faltar ou não abrir). Mas se o temporário já não existe, o `move`
// chegou a trocar antes de falhar: o definitivo é o novo, e não pode ser apagado.
async function trocar(dir, origem, destino) {
  const mover = async () => {
    const handle = await dir.getFileHandle(origem);
    falharMoveDeTeste();
    await renomear(dir, handle, destino);
  };
  try {
    await mover();
  } catch (_) {
    if (!(await existe(dir, origem))) return;
    await dir.removeEntry(destino).catch(ignorarSeAusente);
    await mover();
  }
}

// O nome por que o worker e a página veem o arquivo `nome`. O Safari guarda "ó" como "o" + acento (NFD) e lista
// assim; o app grava com a letra única (NFC). Se o NFC existe, é ele (é o que o app usa). Senão, fica o nome
// como está: num navegador com o arquivo NFD de verdade ele continua acessível pelo próprio nome.
async function nomeNormal(dir, nome) {
  const normal = nome.normalize("NFC");
  if (normal === nome) return nome;
  if (await existe(dir, normal)) return normal;
  return nome;
}

// Os nomes dos arquivos do projeto `base`, em ordem (o `.axarq`, o diário, as cópias e os temporários).
async function nomesDoProjeto(dir, base) {
  const nomes = [];
  const baseNormal = base.normalize("NFC");
  for await (const entrada of dir.values()) {
    if (entrada.kind !== "file") continue;
    const nome = await nomeNormal(dir, entrada.name);
    if (ehDoProjeto(baseNormal, nome.normalize("NFC"))) nomes.push(nome);
  }
  return nomes.sort();
}

// Uma troca que parou depois de escrever o temporário e antes do `move` deixa o conteúdo novo só nele
// (o `.axarq` ou o diário). Com a posse, cada `X.tmp` cujo `X` falta vira `X`, antes de qualquer
// leitura: assim o diário recuperável aparece, e não um diário vazio que apagaria os passos. Sem
// `move`, nada muda. Um erro deixa o temporário como está: ele continua inteiro, e a próxima abertura
// tenta de novo. Exceção: um diário (sem `.axarq`) cujo definitivo falta não pode passar por ausente,
// porque a página criaria um diário vazio por cima do temporário; então o erro sobe e a abertura falha.
// `aindaComPosse` é conferido antes de cada `move`: se a página já desistiu, para. Devolve
// os nomes definitivos promovidos (a página avisa quando o `.axarq` foi).
async function promoverTemporarios(dir, base, aindaComPosse) {
  const nomes = await nomesDoProjeto(dir, base);
  const promovidos = [];
  for (const nome of nomes) {
    if (!nome.endsWith(SUFIXO_TEMPORARIO)) continue;
    if (!aindaComPosse()) break;
    const definitivo = nome.slice(0, -SUFIXO_TEMPORARIO.length);
    if (nomes.includes(definitivo)) continue;
    try {
      const handle = await dir.getFileHandle(nome);
      if (typeof handle.move !== "function") continue;
      if (teste.atrasoPromocaoMs > 0) await esperar(teste.atrasoPromocaoMs);
      // O definitivo pode ter aparecido enquanto o temporário esperava: então ele fica (e o temporário também).
      if (await existe(dir, definitivo)) continue;
      falharMoveDeTeste();
      await renomear(dir, handle, definitivo);
      promovidos.push(definitivo);
    } catch (erro) {
      // Fica o temporário, com os bytes inteiros (ver o comentário da função sobre o diário).
      if (!definitivo.endsWith(".axarq") && !(await existe(dir, definitivo))) throw erro;
    }
  }
  return promovidos;
}

// `true` se o arquivo `nome` existe e tem exatamente os bytes dados (tamanho e conteúdo). Um erro de leitura
// sobe, e não conta como diferente: quem chama não reescreve nem apaga um arquivo que não pôde ser lido.
async function temOsMesmosBytes(dir, nome, bytes) {
  const atual = await lerArquivo(dir, nome);
  if (!atual) return false;
  const esperado = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const lidos = new Uint8Array(atual.bytes);
  if (lidos.byteLength !== esperado.byteLength) return false;
  for (let i = 0; i < lidos.byteLength; i++) {
    if (lidos[i] !== esperado[i]) return false;
  }
  return true;
}

// Gravação atômica: o conteúdo novo vai para `<nome>.tmp` inteiro, e só então o temporário recebe o
// nome definitivo. Uma queda antes da troca deixa o conteúdo antigo; depois dela, o novo. Sem `move`
// (navegador anterior ao Safari 15.2), o definitivo é escrito direto, e o `.tmp` fica como cópia de
// reserva até a próxima abertura; aí uma queda no meio pode deixar o definitivo cortado.
async function gravarAtomico(dir, nome, bytes) {
  const temporario = nome + SUFIXO_TEMPORARIO;
  // Um temporário que já tem estes bytes (uma troca que parou antes do move) é a única cópia boa: não é reescrito,
  // e uma escrita curta não chega a cortá-lo. A troca segue igual.
  if (!(await temOsMesmosBytes(dir, temporario, bytes))) {
    try {
      await escreverInteiro(await dir.getFileHandle(temporario, { create: true }), bytes);
    } catch (erro) {
      // A escrita falhou: o temporário cortado é apagado. Se apagar também falhar, sai o erro da escrita mesmo
      // assim, e o temporário cortado pode ficar (o README diz o que isso significa).
      await apagar(dir, temporario).catch(() => {});
      throw erro;
    }
  }
  const sabeMover = typeof (await dir.getFileHandle(temporario)).move === "function";
  if (sabeMover) {
    await trocar(dir, temporario, nome);
    return;
  }
  await escreverInteiro(await dir.getFileHandle(nome, { create: true }), bytes);
}

async function acrescentar(dir, nome, bytes) {
  const arquivo = await dir.getFileHandle(nome, { create: true });
  const acesso = await arquivo.createSyncAccessHandle();
  try {
    const antes = await acesso.getSize();
    try {
      escreverTudo(acesso, bytes, antes);
    } catch (erro) {
      // Uma gravação curta deixa um pedaço do registro no fim do diário: ele volta ao tamanho de antes.
      await acesso.truncate(antes);
      await acesso.flush();
      throw erro;
    }
    await acesso.flush();
  } finally {
    await acesso.close();
  }
}

async function apagar(dir, nome) {
  await dir.removeEntry(nome).catch(ignorarSeAusente);
}

// Pede o lock do projeto (um só dono no navegador inteiro) para o pedido `id`. Sem lock, `false`: a outra
// aba o tem.
async function pedirLock(chave, id) {
  if (posses.has(chave)) return true;
  const tentativas = recemSoltadas.has(chave) ? 40 : 1;
  for (let i = 0; i < tentativas; i++) {
    const ok = await new Promise((resolver) => {
      navigator.locks.request("axiordos:" + chave, { ifAvailable: true }, (lock) => {
        if (!lock) {
          resolver(false);
          return undefined;
        }
        // Segura o lock até `soltarBase` (ou até o worker morrer com a aba).
        return new Promise((liberar) => {
          posses.set(chave, { liberar, obtidaPor: id });
          recemSoltadas.delete(chave);
          resolver(true);
        });
      });
    });
    if (ok) return true;
    if (i + 1 < tentativas) await esperar(25);
  }
  return false;
}

// Solta só a posse deste projeto. As outras continuam com esta aba.
function soltarBase(base) {
  const chave = chaveDe(base);
  const posse = posses.get(chave);
  if (!posse) return;
  posses.delete(chave);
  recemSoltadas.add(chave);
  posse.liberar();
}

// Solta as posses que o pedido `id` pegou, e só elas (as de pedidos anteriores ficam com esta aba).
function soltarObtidasPor(id) {
  for (const [chave, posse] of posses) {
    if (posse.obtidaPor !== id) continue;
    posses.delete(chave);
    recemSoltadas.add(chave);
    posse.liberar();
  }
}

// A página desistiu do pedido `id` (prazo vencido). Se ele ainda está na fila, marca para não rodar; em
// qualquer caso, solta a posse que ele pegou. Pedido já terminado: só a posse dele é solta, e nada fica marcado.
function desistir(id) {
  if (pendentes.has(id)) desistidos.add(id);
  // Promovendo temporários com a posse deste pedido: ela sai depois do `move` (ver `posse`), e não no meio dele.
  if (promovendo !== id) soltarObtidasPor(id);
}

// Um pedido com `id` acabou (ou foi pulado): sai das listas de pendentes e de desistidos.
function terminarPedido(id) {
  if (id === undefined) return;
  pendentes.delete(id);
  desistidos.delete(id);
}

// Há algum arquivo com este nome base, sem diferenciar maiúsculas (num sistema que não as distingue,
// "Obra" e "obra" são o mesmo projeto).
async function existeAlgumDoProjeto(dir, base) {
  const chave = chaveDe(base);
  for await (const entrada of dir.values()) {
    if (ehDoProjeto(chave, chaveDe(entrada.name))) return true;
  }
  return false;
}

async function tratarOp(mensagem) {
  const n = mensagem.n;
  if (quebrada) {
    self.postMessage({ tipo: "recusada", n });
    return;
  }
  try {
    if (teste.atrasoMs > 0) await esperar(teste.atrasoMs);
    if (teste.falharProxima > 0) {
      teste.falharProxima -= 1;
      if (teste.falharProxima === 0) throw new Error("falha provocada pelo teste");
    }
    const dir = await pastaDoProjeto();
    if (mensagem.operacao === "gravar") {
      await gravarAtomico(dir, mensagem.nome, mensagem.bytes);
    } else if (mensagem.operacao === "acrescentar") {
      await acrescentar(dir, mensagem.nome, mensagem.bytes);
    } else if (mensagem.operacao === "apagar") {
      await apagar(dir, mensagem.nome);
    } else {
      throw new Error("operação desconhecida: " + mensagem.operacao);
    }
    self.postMessage({ tipo: "feito", n });
  } catch (erro) {
    quebrada = true;
    self.postMessage({ tipo: "erro", n, mensagem: textoDo(erro) });
  }
}

async function tratar(mensagem) {
  const id = mensagem.id;
  try {
    switch (mensagem.tipo) {
      case "listar": {
        const dir = await pastaDoProjeto();
        const arquivos = [];
        for await (const entrada of dir.values()) {
          if (entrada.kind !== "file") continue;
          const nome = await nomeNormal(dir, entrada.name);
          arquivos.push({ nome, data: await dataDe(dir, nome) });
        }
        self.postMessage({ tipo: "listado", id, arquivos });
        return;
      }
      case "posse": {
        const chave = chaveDe(mensagem.base);
        const ok = await pedirLock(chave, id);
        // Depois de `desistir` a página não espera mais: nada mais é lido nem trocado sem a posse. Se a
        // desistência chegou enquanto o lock era pedido, a posse que acabou de vir sai já.
        const aindaComPosse = () => !desistidos.has(id);
        if (ok && !aindaComPosse()) {
          soltarObtidasPor(id);
          return;
        }
        try {
          if (teste.atrasoPosseMs > 0) await esperar(teste.atrasoPosseMs);
          if (teste.falharPosse > 0) {
            teste.falharPosse -= 1;
            throw new Error("posse recusada pelo teste");
          }
          const dir = await pastaDoProjeto();
          let promovidos = [];
          promovendo = id;
          try {
            if (ok && mensagem.carregar) promovidos = await promoverTemporarios(dir, mensagem.base, aindaComPosse);
          } finally {
            promovendo = null;
          }
          // Desistiu durante a promoção: a posse sai agora, depois do último `move` (o `desistir` não soltou).
          if (!aindaComPosse()) {
            soltarObtidasPor(id);
            return;
          }
          const arquivos = [];
          const transferir = [];
          for (const nome of await nomesDoProjeto(dir, mensagem.base)) {
            if (!aindaComPosse()) return;
            if (!mensagem.carregar) {
              arquivos.push({ nome, data: await dataDe(dir, nome) });
              continue;
            }
            const lido = await lerArquivo(dir, nome);
            if (!lido) continue;
            transferir.push(lido.bytes);
            arquivos.push({ nome, data: lido.data, bytes: lido.bytes });
          }
          if (!aindaComPosse()) return;
          self.postMessage({ tipo: "posse", id, ok, arquivos, promovidos }, transferir);
        } catch (erro) {
          // A posse foi concedida agora e a página não vai usá-la (ou desistiu no meio): o lock não fica preso
          // nesta aba. Só sai a posse que este pedido pegou (`soltarObtidasPor`), nunca a que já existia.
          if (ok) soltarObtidasPor(id);
          throw erro;
        }
        return;
      }
      case "reservar": {
        const dir = await pastaDoProjeto();
        let escolhida = null;
        for (const base of mensagem.candidatos) {
          if (desistidos.has(id)) break;
          const chave = chaveDe(base);
          if (posses.has(chave)) continue;
          if (!(await pedirLock(chave, id))) continue;
          if (teste.falharReserva > 0) {
            teste.falharReserva -= 1;
            throw new Error("reserva recusada pelo teste");
          }
          if (await existeAlgumDoProjeto(dir, base)) {
            soltarBase(base);
            continue;
          }
          escolhida = base;
          break;
        }
        if (desistidos.has(id)) {
          // A página desistiu enquanto a reserva corria: o que ela pegou volta, e não há resposta.
          soltarObtidasPor(id);
          return;
        }
        self.postMessage({ tipo: "reservado", id, base: escolhida });
        return;
      }
      case "ler": {
        const dir = await pastaDoProjeto();
        const lido = await lerArquivo(dir, mensagem.nome);
        self.postMessage({ tipo: "lido", id, bytes: lido ? lido.bytes : null }, lido ? [lido.bytes] : []);
        return;
      }
      case "sincronizar": {
        self.postMessage({ tipo: "sincronizado", id, quebrada });
        return;
      }
      case "soltar": {
        soltarBase(mensagem.base);
        return;
      }
      case "op": {
        await tratarOp(mensagem);
        return;
      }
      default:
        return;
    }
  } catch (erro) {
    // Uma reserva que falha depois de pegar a trava de um candidato devolve essa trava: ninguém mais a solta.
    if (mensagem.tipo === "reservar") soltarObtidasPor(id);
    if (id !== undefined) {
      self.postMessage({ tipo: "falha", id, mensagem: textoDo(erro) });
    }
  }
}

function configurarTeste(mensagem) {
  if ("atrasoMs" in mensagem) teste.atrasoMs = mensagem.atrasoMs;
  if ("atrasoPosseMs" in mensagem) teste.atrasoPosseMs = mensagem.atrasoPosseMs;
  if ("atrasoPromocaoMs" in mensagem) teste.atrasoPromocaoMs = mensagem.atrasoPromocaoMs;
  if ("falharProxima" in mensagem) teste.falharProxima = mensagem.falharProxima;
  if ("falharMove" in mensagem) teste.falharMove = mensagem.falharMove;
  if ("falharPosse" in mensagem) teste.falharPosse = mensagem.falharPosse;
  if ("falharReserva" in mensagem) teste.falharReserva = mensagem.falharReserva;
  if ("falharPasta" in mensagem) teste.falharPasta = mensagem.falharPasta;
  if ("escritaCurta" in mensagem) teste.escritaCurta = mensagem.escritaCurta;
  if ("falharLeitura" in mensagem) teste.falharLeitura = mensagem.falharLeitura;
  if ("prenderProxima" in mensagem) teste.prenderProxima = mensagem.prenderProxima;
  if ("limiteOcupadoMs" in mensagem) teste.limiteOcupadoMs = mensagem.limiteOcupadoMs;
  if ("saltarRelogioMs" in mensagem) teste.saltoRelogioMs += mensagem.saltarRelogioMs;
  if (mensagem.morrer) {
    setTimeout(() => {
      throw new Error("morte provocada pelo teste");
    }, 0);
  }
}

// O relógio do worker. Os saltos de teste (`saltarRelogioMs`) imitam o iPad dormindo.
function agoraDoWorker() {
  return performance.now() + teste.saltoRelogioMs;
}

// Soma na operação atual o tempo desde a última soma, no máximo TETO_POR_PULSO_MS. Um salto grande (o iPad
// dormiu no meio) conta só esse teto, e não as horas dormidas.
function somarOcupado() {
  if (!ocupado) return;
  const agora = agoraDoWorker();
  ocupado.acumulado += Math.min(Math.max(0, agora - ocupado.ultimo), TETO_POR_PULSO_MS);
  ocupado.ultimo = agora;
}

// Há quanto tempo acordado a operação da fila roda (0 se a fila está parada). Soma o que falta desde o último pulso.
function ocupadoHaMs() {
  if (!ocupado) return 0;
  somarOcupado();
  return Math.round(ocupado.acumulado);
}

// O ping responde na hora, fora da fila: é assim que a página sabe que o worker vive mesmo com uma
// gravação longa na frente. O `limiteMs` só sai quando a mensagem de teste o trocou.
function responderPing(mensagem) {
  const resposta = { tipo: "pong", id: mensagem.id, ocupadoHaMs: ocupadoHaMs() };
  if (teste.limiteOcupadoMs > 0) resposta.limiteMs = teste.limiteOcupadoMs;
  self.postMessage(resposta);
}

// Um pedido da fila. Se a página já desistiu dele, não roda e não responde. Senão avisa que começou (se tem
// `id`), segura a operação de teste se for o caso, e roda. Enquanto roda, `ocupado` conta o tempo acordado
// (ver `somarOcupado`), e o pulso para no fim.
async function executar(mensagem) {
  const id = mensagem ? mensagem.id : undefined;
  if (id !== undefined && desistidos.has(id)) {
    terminarPedido(id);
    return;
  }
  if (id !== undefined) self.postMessage({ tipo: "comecou", id });
  ocupado = { acumulado: 0, ultimo: agoraDoWorker(), pulso: setInterval(somarOcupado, PULSO_OCUPADO_MS) };
  try {
    if (teste.prenderProxima > 0) {
      teste.prenderProxima -= 1;
      await new Promise(() => {});
    }
    await tratar(mensagem);
  } finally {
    clearInterval(ocupado.pulso);
    ocupado = null;
    terminarPedido(id);
  }
}

// Uma mensagem por vez, na ordem em que chegaram: é isso que mantém as gravações em ordem. As de
// teste, o ping e o desistir não entram na fila (valem já, mesmo com a fila ocupada).
self.onmessage = (evento) => {
  const mensagem = evento.data;
  if (mensagem && mensagem.tipo === "teste") {
    configurarTeste(mensagem);
    return;
  }
  if (mensagem && mensagem.tipo === "ping") {
    responderPing(mensagem);
    return;
  }
  if (mensagem && mensagem.tipo === "desistir") {
    desistir(mensagem.id);
    return;
  }
  if (mensagem && mensagem.id !== undefined) pendentes.add(mensagem.id);
  filaDeOperacoes = filaDeOperacoes.then(() => executar(mensagem));
};
