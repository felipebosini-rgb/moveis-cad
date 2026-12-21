// Ponte com o armazenamento privado do navegador (OPFS) para o PWA do iPad (T0-c3).
//
// Roda num Web Worker: só ali existe `createSyncAccessHandle` (no Safari, desde 15.2). A página
// mantém um espelho em memória (crates/web/src/opfs.rs) e manda cada gravação para cá, em ordem.
// Este worker aplica as operações UMA A UMA (uma fila de promessas) e responde com o número de
// cada uma, para a página saber o que já está no aparelho.
//
// Mensagens que chegam:
//   {tipo:"carregar", id}                  -> {tipo:"carregado", id, arquivos:[{nome, bytes, data}]}
//   {tipo:"posse", id, base}               -> {tipo:"posse", id, ok}   (Web Locks: um dono por projeto)
//   {tipo:"soltar"}                        -> solta a posse do projeto
//   {tipo:"op", n, operacao, nome, bytes}  -> {tipo:"feito", n}  ou  {tipo:"erro", n, mensagem}
//   operacao: "gravar" (tudo-ou-nada), "acrescentar" (no fim), "apagar" (inexistente não é erro)
//
// Os arquivos ficam em <origem>/projetos/. Um `.tmp` sobrando de uma queda é ignorado na carga.
"use strict";

const PASTA = "projetos";
const SUFIXO_TEMPORARIO = ".tmp";

let pastaDosProjetos = null;
let filaDeOperacoes = Promise.resolve();
let soltarPosse = null;

function pastaDoProjeto() {
  if (!pastaDosProjetos) {
    pastaDosProjetos = navigator.storage
      .getDirectory()
      .then((raiz) => raiz.getDirectoryHandle(PASTA, { create: true }));
  }
  return pastaDosProjetos;
}

function ignorarSeAusente(erro) {
  if (erro && erro.name === "NotFoundError") return;
  throw erro;
}

// Escreve os bytes inteiros no handle e fecha. O handle só existe enquanto o sync access handle
// está aberto; `close()` é o que libera o arquivo para o próximo passo.
async function escreverInteiro(handle, bytes) {
  const acesso = await handle.createSyncAccessHandle();
  try {
    acesso.truncate(0);
    acesso.write(bytes, { at: 0 });
    acesso.flush();
  } finally {
    acesso.close();
  }
}

// Gravação atômica: o conteúdo novo vai para `<nome>.tmp` inteiro e só então o temporário
// recebe o nome definitivo (`move`, que troca o arquivo). Uma queda antes da troca deixa o
// conteúdo antigo; depois dela, o novo. Sem `move` (navegador antigo), escreve o definitivo
// direto: aí uma queda no meio pode deixar o arquivo cortado (ver o relatório da T0-c3).
async function gravarAtomico(dir, nome, bytes) {
  const temporario = await dir.getFileHandle(nome + SUFIXO_TEMPORARIO, { create: true });
  await escreverInteiro(temporario, bytes);
  if (typeof temporario.move === "function") {
    await temporario.move(nome);
    return;
  }
  const definitivo = await dir.getFileHandle(nome, { create: true });
  await escreverInteiro(definitivo, bytes);
  await dir.removeEntry(nome + SUFIXO_TEMPORARIO).catch(ignorarSeAusente);
}

async function acrescentar(dir, nome, bytes) {
  const arquivo = await dir.getFileHandle(nome, { create: true });
  const acesso = await arquivo.createSyncAccessHandle();
  try {
    acesso.write(bytes, { at: acesso.getSize() });
    acesso.flush();
  } finally {
    acesso.close();
  }
}

async function apagar(dir, nome) {
  await dir.removeEntry(nome).catch(ignorarSeAusente);
}

async function carregarTudo(dir) {
  const arquivos = [];
  for await (const entrada of dir.values()) {
    if (entrada.kind !== "file" || entrada.name.endsWith(SUFIXO_TEMPORARIO)) continue;
    const arquivo = await entrada.getFile();
    arquivos.push({
      nome: entrada.name,
      bytes: await arquivo.arrayBuffer(),
      data: arquivo.lastModified,
    });
  }
  return arquivos;
}

// Pede a posse do projeto: o lock dura enquanto esta aba (este worker) estiver viva, ou até
// `soltar`. Se outra aba já tem o lock, a resposta é `ok: false` e a página abre só para leitura.
function pedirPosse(base) {
  const liberou = soltarPosse !== null;
  if (soltarPosse) {
    soltarPosse();
    soltarPosse = null;
  }
  const tentar = () =>
    new Promise((resolver) => {
      navigator.locks.request("axiordos:" + base, { ifAvailable: true }, (lock) => {
        if (!lock) {
          resolver(false);
          return undefined;
        }
        resolver(true);
        // Segura o lock até `soltarPosse` ser chamado (ou o worker morrer com a aba).
        return new Promise((soltar) => {
          soltarPosse = soltar;
        });
      });
    });
  return tentar().then((ok) => {
    if (ok || !liberou) return ok;
    // O lock anterior pode ainda estar em liberação: uma nova tentativa curta resolve a corrida.
    return new Promise((r) => setTimeout(r, 100)).then(tentar);
  });
}

async function tratar(mensagem) {
  try {
    switch (mensagem.tipo) {
      case "carregar": {
        const dir = await pastaDoProjeto();
        const arquivos = await carregarTudo(dir);
        self.postMessage(
          { tipo: "carregado", id: mensagem.id, arquivos },
          arquivos.map((a) => a.bytes),
        );
        return;
      }
      case "posse": {
        const ok = await pedirPosse(mensagem.base);
        self.postMessage({ tipo: "posse", id: mensagem.id, ok });
        return;
      }
      case "soltar": {
        if (soltarPosse) soltarPosse();
        soltarPosse = null;
        return;
      }
      case "op": {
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
        self.postMessage({ tipo: "feito", n: mensagem.n });
        return;
      }
      default:
        return;
    }
  } catch (erro) {
    const texto = String((erro && erro.message) || erro);
    if (mensagem.tipo === "op") {
      self.postMessage({ tipo: "erro", n: mensagem.n, mensagem: texto });
    } else if (mensagem.id !== undefined) {
      self.postMessage({ tipo: "falha", id: mensagem.id, mensagem: texto });
    }
  }
}

// Uma mensagem por vez, na ordem em que chegaram: é isso que mantém as gravações em ordem.
self.onmessage = (evento) => {
  filaDeOperacoes = filaDeOperacoes.then(() => tratar(evento.data));
};
