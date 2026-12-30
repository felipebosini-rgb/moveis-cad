// Teste de navegador do armazenamento do iPad (T0-c3): o projeto fica guardado no OPFS do aparelho.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque) e confere:
//   importar -> aparece na lista -> recarregar -> continua na lista e abre igual;
//   renomear -> recarregar sem salvar -> oferece recuperação -> Recuperar -> nome novo;
//   salvar -> recarregar -> sem recuperação;
//   exportar (o download) -> o arquivo abre de novo como projeto, com o nome renomeado;
//   exportar pela lista -> os bytes são os que estão no OPFS (o último salvo);
//   apagar -> some da lista, do OPFS, e leva junto o temporário e as cópias do diário;
//   duas abas com o mesmo projeto -> a segunda abre só para leitura, e não apaga o projeto;
//   a segunda aba que abre depois do salvar da primeira vê o salvo (espelho fresco);
//   importar o mesmo arquivo em duas abas -> o segundo vai como "-2", sem sobrescrever;
//   nomes: NFD vira NFC, sem diferenciar maiúsculas, e limite em bytes;
//   "Guardando…" aparece enquanto o worker atrasa, e some depois ("Guardado");
//   falha de gravação (injetada no worker): o salvar mostra erro, a exportação de emergência sai,
//     e ao recarregar fica o projeto antigo com o diário (passos) ou o novo, nunca o antigo sem os passos;
//   falha do `move` (uma vez: o caminho de reserva apaga e tenta de novo; duas: o temporário abre na
//     próxima vez e a troca é completada);
//   "Voltar à lista" na recuperação deixa o diário como estava;
//   worker que não sobe (404) ou não responde (sem pong em 10 s, desde o primeiro ping: 15 s) -> mensagem e "Recarregar";
//   worker que morre depois de carregar -> o mesmo aviso forte da falha de gravação;
//   o `move` do diário falha duas vezes depois de guardado -> ao recarregar, a recuperação (com os 2
//     passos) ou o nome novo; nunca o antigo sem recuperação;
//   leitura atrasada 16,5 s -> a leitura espera na fila sem prazo (só ping): nenhum "Não foi possível guardar";
//   gravação parada -> Projetos vai à lista sem perguntar (a alteração volta com a aba); Recarregar pede
//     confirmação na tela, com "Exportar agora";
//   posse que falha depois de concedida -> a outra aba abre o projeto com a posse de escrita;
//   só o temporário existe -> a lista exporta a cópia de reserva, e abrir completa a troca.
//   temporário bom que ninguém reescreve: a troca recusada duas vezes responde o erro da troca (e não o da
//     escrita curta), a cópia inteira sobrevive, a promoção recusada deixa a cópia, e a abertura seguinte completa a troca;
//   primeira gravação curta (projeto novo): o temporário cortado é apagado, e recarregar não mostra projeto fantasma;
//   promoção: o definitivo que aparece durante o atraso não é trocado pelo temporário;
//   escrita curta no diário: o .recuperacao tem o mesmo conteúdo antes e depois da falha (sem recarregar);
//   nomes com acento: um temporário com acento abre e promove; "Novo projeto" digitado decomposto vira "-2".
//   leitura recusada de um temporário bom: a gravação responde o erro da leitura, e o temporário não é reescrito nem apagado;
//   promoção de diário recusada (o definitivo falta): a abertura diz o erro e não cria diário vazio; reabrir oferece os 2 passos.
//   nove operações de 2 s seguidas (18 s) -> o fechar espera o aparelho (mais de 15 s) e fecha sem aviso (o prazo
//     do sincronizar conta da fila, não do envio);
//   worker morto em silêncio (terminate, sem onerror) -> o aviso "não respondeu a tempo" em até 17 s (15 nominais);
//   operação presa (prenderProxima) -> "parado há mais de um minuto" depois do limite de teste (3 s);
//   ping com a fila ocupada -> o pong vem na hora e diz há quanto a gravação roda;
//   pedido curto (menos de 5 s na fila) -> nenhum ping enviado;
//   salto de relógio de 90 s no meio de uma gravação -> o pong não conta o tempo dormido;
//   posse atrasada 70 s -> a aba desiste no prazo (60 s, tique de 65 s), e outra aba abre o projeto para escrever;
//   desistir só solta o que o pedido pegou (ids altos, direto ao worker, conferido com navigator.locks):
//     reserva desistida solta o livre e deixa o aberto; posse atrasada de um projeto aberto não solta a trava
//     dele; posse na fila desistida nem começa;
//   desistir durante a promoção de temporários segura a trava até o move acabar, e solta depois;
//   reservar que falha depois de pegar a posse não deixa a trava presa.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/opfs.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta da captura;
// padrão /tmp). Usa o Chromium do Playwright que já está instalado (não roda `playwright install`).
//
// As falhas e atrasos do worker vêm de mensagens de teste ({tipo: "teste"}) que este script envia
// pelo objeto Worker da página (guardado por um gancho antes de a página carregar). A casca nunca as manda.

import { createServer } from 'node:http';
import { createHash } from 'node:crypto';
import { readFile, writeFile, stat, mkdtemp } from 'node:fs/promises';
import { extname, join, normalize, dirname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const EXEMPLO = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v22.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';

const OPCOES_IPAD = {
  viewport: { width: 1180, height: 820 },
  deviceScaleFactor: 2,
  isMobile: true,
  hasTouch: true,
  acceptDownloads: true,
};

const TIPOS = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
};

// Guarda cada Worker criado pela página (o do armazenamento é o único), para o teste lhe mandar
// mensagens de teste. Roda antes de qualquer script da página.
const GANCHO_WORKER = `
  const Original = window.Worker;
  window.Worker = function (...args) {
    const worker = new Original(...args);
    (window.__workers ??= []).push(worker);
    return worker;
  };
`;

// Imita a assinatura do WebKit (Safari/iPad): `FileSystemFileHandle.move` exige os dois argumentos
// (pasta e nome). Com um só, rejeita com o mesmo erro do Safari. Entra na frente do worker, então vale
// para todos os blocos: uma chamada com um argumento não pode voltar sem o teste acusar.
const IMITACAO_WEBKIT = `"use strict";
(() => {
  const moverOriginal = FileSystemFileHandle.prototype.move;
  if (typeof moverOriginal !== "function") return;
  FileSystemFileHandle.prototype.move = function (...args) {
    if (args.length < 2) return Promise.reject(new TypeError("Not enough arguments"));
    return moverOriginal.apply(this, args);
  };
})();
`;

// O worker sai como `opfs-worker.js?v=<hash>` (ver src/opfs.rs): a rota casa com ou sem a busca.
const ROTA_WORKER = /\/opfs-worker\.js(\?.*)?$/;

// Imita o Safari no nome (NFD): o `values()` do worker devolve os nomes decompostos, e `getFileHandle` e
// `removeEntry` tratam NFC e NFD como o mesmo arquivo. Entra antes do worker, só no bloco que o usa.
const IMITACAO_NFD = `"use strict";
(() => {
  const ec = (s) => String(s).normalize("NFC");
  const dir = FileSystemDirectoryHandle.prototype;
  const valuesOriginal = dir.values;
  dir.values = function () {
    const original = valuesOriginal.call(this);
    return (async function* () {
      for await (const entrada of original) {
        yield { kind: entrada.kind, name: entrada.name.normalize("NFD") };
      }
    })();
  };
  const obterOriginal = dir.getFileHandle;
  dir.getFileHandle = function (nome, opcoes) {
    return obterOriginal.call(this, ec(nome), opcoes);
  };
  const removerOriginal = dir.removeEntry;
  dir.removeEntry = function (nome, opcoes) {
    return removerOriginal.call(this, ec(nome), opcoes);
  };
})();
`;

function servir() {
  const servidor = createServer(async (pedido, resposta) => {
    try {
      const caminho = normalize(decodeURIComponent(new URL(pedido.url, 'http://x').pathname));
      let arquivo = join(DIST, caminho === '/' ? 'index.html' : caminho);
      if (arquivo !== DIST && !arquivo.startsWith(DIST + sep)) throw new Error('fora da pasta');
      if ((await stat(arquivo)).isDirectory()) arquivo = join(arquivo, 'index.html');
      const original = await readFile(arquivo);
      const corpo = caminho === '/opfs-worker.js' ? Buffer.concat([Buffer.from(IMITACAO_WEBKIT), original]) : original;
      resposta.writeHead(200, { 'content-type': TIPOS[extname(arquivo)] ?? 'application/octet-stream' });
      resposta.end(corpo);
    } catch {
      resposta.writeHead(404, { 'content-type': 'text/plain' });
      resposta.end('nao encontrado');
    }
  });
  return new Promise((ok) => servidor.listen(0, '127.0.0.1', () => ok(servidor)));
}

const falhas = [];
function confere(condicao, descricao) {
  console.log(`${condicao ? 'ok   ' : 'FALHA'} ${descricao}`);
  if (!condicao) falhas.push(descricao);
}

function ligarErros(pagina, erros) {
  pagina.on('pageerror', (erro) => erros.push(`excecao: ${erro.message}`));
  pagina.on('console', (msg) => {
    if (msg.type() === 'error') erros.push(`console: ${msg.text()}`);
  });
}

async function novoContexto(navegador, extra = {}) {
  const contexto = await navegador.newContext({ ...OPCOES_IPAD, ...extra });
  await contexto.addInitScript(GANCHO_WORKER);
  return contexto;
}

// Manda uma mensagem de teste ao worker da página (só o teste faz isso).
async function testeDoWorker(pagina, flags) {
  await pagina.evaluate((f) => window.__workers.at(-1).postMessage({ tipo: 'teste', ...f }), flags);
}

async function esperarLista(pagina) {
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
}

async function esperarRodape(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction(
    (t) => document.querySelector('footer.rodape')?.textContent?.includes(t),
    texto,
    { timeout: limiteMs },
  );
}

async function esperarErroForte(pagina, trecho, limiteMs = 30_000) {
  await pagina.waitForFunction(
    (t) => [...document.querySelectorAll('.erro-forte')].some((e) => e.textContent.includes(t)),
    trecho,
    { timeout: limiteMs },
  );
}

async function textoDoErroForte(pagina) {
  return pagina.locator('.erro-forte').first().innerText().catch(() => '');
}

async function resumoDaTela(pagina) {
  await pagina.waitForSelector('.resumo', { state: 'attached', timeout: 30_000 });
  await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 30_000 });
  const linhas = await pagina.$$eval('.resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  return Object.fromEntries(linhas);
}

// No tablet, o nome, o resumo e o "Exportar" da Planta e do 3D ficam no "Mais" do cabeçalho; no celular, na página.
// Devolve onde procurar (o painel aberto, ou a página).
async function abrirMaisDoProjeto(pagina) {
  if ((await pagina.locator('body.tablet.com-projeto').count()) === 0) return pagina.locator('main.corpo');
  const painel = pagina.locator('section.mais-do-projeto');
  if ((await painel.count()) === 0) await pagina.locator('header.barra-celular button.botao-mais').click();
  await painel.waitFor({ timeout: 20_000 });
  return painel;
}

async function fecharMaisDoProjeto(pagina) {
  const painel = pagina.locator('section.mais-do-projeto');
  if ((await painel.count()) === 0) return;
  await painel.getByRole('button', { name: 'Fechar', exact: true }).click();
  await painel.waitFor({ state: 'detached', timeout: 20_000 });
}

// Renomeia pelo "Mais" (o campo e o "Renomear" ficam nele); o "Mais" fecha depois.
async function renomearNaPagina(pagina, nome) {
  const onde = await abrirMaisDoProjeto(pagina);
  await onde.locator('label.rotulo-campo input.campo').fill(nome);
  await onde.getByRole('button', { name: 'Renomear', exact: true }).click();
  await fecharMaisDoProjeto(pagina);
}

// Quantos "Renomear" o "Mais" oferece (0 se a aba não deixa renomear).
async function contarRenomear(pagina) {
  const onde = await abrirMaisDoProjeto(pagina);
  const quantos = await onde.getByRole('button', { name: 'Renomear', exact: true }).count();
  await fecharMaisDoProjeto(pagina);
  return quantos;
}

// O "Projetos": a seta do cabeçalho (tablet) ou a da faixa `nav.projetos-abertos`. `null` se nenhuma está à vista.
async function botaoProjetos(pagina) {
  for (const seletor of ['header.barra-celular button.projetos-lista', 'nav.projetos-abertos button.projetos-lista']) {
    const botao = pagina.locator(seletor).first();
    if (await botao.isVisible().catch(() => false)) return botao;
  }
  return null;
}

async function clicarProjetos(pagina) {
  const botao = await botaoProjetos(pagina);
  if (!botao) throw new Error('o "Projetos" não está à vista');
  await botao.click();
}

// Volta à lista se há um projeto aberto (o botão "Projetos" fica na barra do projeto).
async function irParaLista(pagina) {
  const voltar = await botaoProjetos(pagina);
  if (voltar) await voltar.click();
  await esperarLista(pagina);
}

// Fecha a aba do projeto `base` pelo "×" da faixa. "Projetos" não fecha a aba: é o "×" que solta a posse.
// Com um projeto na frente, os abertos ficam na lista que o nome do cabeçalho abre.
async function abrirListaDeAbertos(pagina) {
  const nome = pagina.locator('header.barra-celular button.nome-do-projeto');
  if ((await nome.count()) > 0 && (await pagina.locator('section.lista-de-abertos').count()) === 0) await nome.click();
}

// Espera o projeto "base" sair do cabeçalho e dos abertos (o fechar pode levar o tempo que o aparelho levar).
async function esperarFechada(pagina, base, limiteMs) {
  await pagina.waitForFunction(
    (b) =>
      !(document.querySelector('button.nome-do-projeto')?.getAttribute('aria-label') ?? '').startsWith(`Projetos abertos: ${b}`) &&
      ![...document.querySelectorAll('button.projeto-aberto-fechar')].some((e) => e.getAttribute('aria-label') === `Fechar ${b}`),
    base,
    { timeout: limiteMs },
  );
  // Com outro projeto na frente, o fechado também não pode sobrar na lista dos abertos (que nasce fechada).
  await abrirListaDeAbertos(pagina);
  const sobrou = await pagina.getByRole('button', { name: `Fechar ${base}`, exact: true }).count();
  if (sobrou > 0) throw new Error(`"${base}" continua entre os abertos`);
}

async function fecharAba(pagina, base) {
  await abrirListaDeAbertos(pagina);
  await pagina.getByRole('button', { name: `Fechar ${base}`, exact: true }).click();
  await esperarFechada(pagina, base, 10_000);
}

// Abre o primeiro projeto da lista (o mais recente).
async function abrirPrimeiro(pagina) {
  await pagina.locator('article.projeto').first().getByRole('button', { name: 'Abrir' }).click();
}

// A linha do projeto pelo nome na lista. O localizador é pelo nome, não pelo índice: a lista reordena
// quando um projeto é gravado, e um índice lido antes podia apontar para outro projeto.
async function linhaDe(pagina, base) {
  const textos = await pagina.locator('article.projeto h3').allInnerTexts();
  if (!textos.includes(base)) throw new Error(`sem a linha "${base}" (a lista tem: ${textos.join(', ')})`);
  return pagina.locator('article.projeto', { has: pagina.locator(`h3:text-is("${base}")`) });
}

async function importar(pagina, caminhoOuArquivo) {
  await esperarLista(pagina);
  const antes = await pagina.locator('article.projeto').count();
  await pagina.setInputFiles('input[type=file]', caminhoOuArquivo);
  // Espera a lista crescer (pode ser mais de uma linha, se a aba estava desatualizada).
  await pagina.waitForFunction((n) => document.querySelectorAll('article.projeto').length >= n + 1, antes, {
    timeout: 30_000,
  });
}

async function nomesNoOpfs(pagina) {
  return pagina.evaluate(async () => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos', { create: false });
    const nomes = [];
    for await (const [nome] of pasta.entries()) nomes.push(nome);
    return nomes.sort();
  });
}

// O SHA-256 de um arquivo do OPFS, calculado na própria página.
async function hashNoOpfs(pagina, nome) {
  return pagina.evaluate(async (n) => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    const arquivo = await (await pasta.getFileHandle(n)).getFile();
    const digest = await crypto.subtle.digest('SHA-256', await arquivo.arrayBuffer());
    return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
  }, nome);
}

// Os bytes de um arquivo do OPFS, lidos na própria página (como uma lista de números).
async function bytesNoOpfs(pagina, nome) {
  return pagina.evaluate(async (n) => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    const arquivo = await (await pasta.getFileHandle(n)).getFile();
    return [...new Uint8Array(await arquivo.arrayBuffer())];
  }, nome);
}

// Cria (ou troca) um arquivo do OPFS direto da página de teste: simula um estado deixado pela queda.
async function escreverNoOpfs(pagina, nome, texto) {
  await pagina.evaluate(
    async ([n, t]) => {
      const raiz = await navigator.storage.getDirectory();
      const pasta = await raiz.getDirectoryHandle('projetos', { create: true });
      const escrita = await (await pasta.getFileHandle(n, { create: true })).createWritable();
      await escrita.write(t);
      await escrita.close();
    },
    [nome, texto],
  );
}

// Cria (ou troca) um arquivo do OPFS com bytes exatos, direto da página de teste.
async function escreverBytesNoOpfs(pagina, nome, bytes) {
  await pagina.evaluate(
    async ([n, lista]) => {
      const raiz = await navigator.storage.getDirectory();
      const pasta = await raiz.getDirectoryHandle('projetos', { create: true });
      const escrita = await (await pasta.getFileHandle(n, { create: true })).createWritable();
      await escrita.write(new Uint8Array(lista));
      await escrita.close();
    },
    [nome, [...bytes]],
  );
}

// Manda ao worker uma operação `gravar` numerada (`n`) com os bytes dados, direto, sem passar pela tela.
async function gravarPeloWorker(pagina, n, nome, bytes) {
  await pagina.evaluate(
    ({ n, nome, lista }) =>
      window.__workers.at(-1).postMessage({ tipo: 'op', n, operacao: 'gravar', nome, bytes: new Uint8Array(lista) }),
    { n, nome, lista: [...bytes] },
  );
}

// Espera a resposta da operação numerada `n` ("feito" ou "erro") nas mensagens gravadas. `null` se não chegou.
async function esperarOperacao(pagina, n, limiteMs = 15_000) {
  return pagina.evaluate(
    ({ n, limiteMs }) =>
      new Promise((ok) => {
        const inicio = performance.now();
        const olhar = () => {
          const achada = window.__mensagens.find((m) => m?.n === n && (m?.tipo === 'feito' || m?.tipo === 'erro'));
          if (achada) return ok(achada);
          if (performance.now() - inicio >= limiteMs) return ok(null);
          setTimeout(olhar, 50);
        };
        olhar();
      }),
    { n, limiteMs },
  );
}

// O SHA-256 (hex) de um texto, para comparar com `hashNoOpfs`.
function sha256Texto(texto) {
  return createHash('sha256').update(texto).digest('hex');
}

// Os arquivos de diário (`.recuperacao...`) do OPFS, com o SHA-256 de cada um, em ordem.
async function hashDosRecuperacoes(pagina) {
  const nomes = (await nomesNoOpfs(pagina)).filter((n) => n.includes('.recuperacao')).sort();
  const hashes = [];
  for (const nome of nomes) hashes.push(`${nome}=${await hashNoOpfs(pagina, nome)}`);
  return hashes;
}

async function removerDoOpfs(pagina, nome) {
  await pagina.evaluate(async (n) => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    await pasta.removeEntry(n);
  }, nome);
}

async function baixarBytes(download) {
  const pastaTemp = await mkdtemp(join(tmpdir(), 'axiordos-export-'));
  const caminho = join(pastaTemp, download.suggestedFilename());
  await download.saveAs(caminho);
  return { nome: download.suggestedFilename(), bytes: await readFile(caminho) };
}

async function ehZip(bytes) {
  return bytes.length > 2 && bytes.subarray(0, 2).toString('latin1') === 'PK';
}

async function capturar(pagina, nome) {
  const caminho = join(CAPTURAS, nome);
  await pagina.screenshot({ path: caminho }).catch(() => {});
  console.log(`captura: ${caminho}`);
}

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true });
const errosGerais = [];

// Um bloco por contexto: cada um começa com o OPFS vazio.
// `errosEsperados`: o bloco derruba o worker (ou o serve com 404) de propósito; o console dele não conta.
async function bloco(nome, corpo, opcoes = {}) {
  const contexto = await novoContexto(navegador, opcoes.contexto ?? {});
  const erros = [];
  try {
    await corpo(contexto, erros);
  } catch (erro) {
    falhas.push(`excecao em "${nome}": ${erro.message}`);
    console.log(`FALHA excecao em "${nome}": ${erro.message}`);
  } finally {
    await contexto.close();
  }
  if (opcoes.errosEsperados) {
    console.log(`  (${erros.length} erro(s) de console esperados neste bloco, não contam)`);
  } else {
    errosGerais.push(...erros);
  }
}

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarLista(pagina);
  return pagina;
}

// Renomeia o projeto aberto e espera o worker confirmar.
async function renomearEEsperar(pagina, nome) {
  await renomearNaPagina(pagina, nome);
  await esperarRodape(pagina, 'Guardado só aqui');
}

// 1. Guardar, recarregar, renomear, recuperar, salvar, exportar, reimportar e apagar.
await bloco('guarda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.waitForSelector('text=Nenhum projeto guardado neste aparelho', { timeout: 30_000 });
  confere(true, 'lista vazia no primeiro uso');

  await importar(pagina, EXEMPLO);
  const nomeLista = await pagina.locator('article.projeto h3').first().innerText();
  confere(nomeLista === 'exemplo-v22', `importar: aparece na lista com o nome do arquivo (${nomeLista})`);
  await esperarRodape(pagina, 'Guardado só aqui');
  confere(true, 'rodape: "Guardado só aqui" depois da importação');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  confere((await pagina.locator('article.projeto').count()) === 1, 'recarregar: o projeto continua na lista');
  await abrirPrimeiro(pagina);
  let resumo = await resumoDaTela(pagina);
  confere(resumo['Paredes'] === '3', `recarregar: abre igual ao importado (paredes ${resumo['Paredes']})`);
  const nomeOriginal = resumo['Projeto'];

  await renomearNaPagina(pagina, 'Obra Renomeada');
  await pagina.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só aqui');
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `renomear: a tela mostra o nome novo (${resumo['Projeto']})`);

  // Sem salvar: recarrega e a recuperação oferece as alterações.
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `recuperação: oferece a alteração pendente ("${titulo}")`);
  await capturar(pagina, 'opfs-recuperacao.png');
  await pagina.click('button:has-text("Recuperar")');
  await pagina.waitForSelector('.resumo', { state: 'attached', timeout: 30_000 });
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `recuperar: volta com o nome novo (${resumo['Projeto']})`);
  confere(nomeOriginal !== 'Obra Renomeada', 'o nome antes da recuperação era outro');

  await pagina.click('header.barra-celular button.botao-salvar');
  await pagina.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { state: 'detached', timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só aqui');
  confere(true, 'salvar: as alterações saem do rodapé de pendência');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  confere((await pagina.locator('section.recuperacao').count()) === 0, 'salvar -> recarregar: sem recuperação');
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `salvar -> recarregar: o nome salvo (${resumo['Projeto']})`);

  // Exportar pelo projeto aberto: o download, depois reimportado como outro projeto.
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    (await abrirMaisDoProjeto(pagina)).getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  await fecharMaisDoProjeto(pagina);
  const { nome: nomeArquivo, bytes: exportado } = await baixarBytes(download);
  confere(nomeArquivo === 'exemplo-v22.axarq', `exportar: nome do arquivo (${nomeArquivo})`);
  confere(await ehZip(exportado), 'exportar: os bytes são um ZIP (.axarq)');
  const caminhoExportado = join(await mkdtemp(join(tmpdir(), 'axiordos-reimport-')), nomeArquivo);
  await writeFile(caminhoExportado, exportado);

  await irParaLista(pagina);
  // Exportar pela lista: os bytes são os do OPFS (o último salvo), e a tela diz isso.
  const hashAntes = await hashNoOpfs(pagina, 'exemplo-v22.axarq');
  const [downloadDaLista] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    (await linhaDe(pagina, 'exemplo-v22')).getByRole('button', { name: 'Exportar' }).click(),
  ]);
  const daLista = await baixarBytes(downloadDaLista);
  const hashDaLista = createHash('sha256').update(daLista.bytes).digest('hex');
  confere(hashDaLista === hashAntes, 'exportar pela lista: os bytes são os do OPFS (o último salvo)');
  confere(daLista.nome === 'exemplo-v22.axarq', `exportar pela lista: nome do arquivo (${daLista.nome})`);
  await esperarRodape(pagina, 'Guardado só aqui');
  await pagina.waitForFunction(() => document.querySelector('p.aviso[role=status]')?.textContent?.includes('ficam de fora'), null, {
    timeout: 20_000,
  });
  confere(true, 'exportar pela lista: a tela diz que o não salvo fica de fora');

  await pagina.setInputFiles('input[type=file]', caminhoExportado);
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 2, null, { timeout: 30_000 });
  await linhaDe(pagina, 'exemplo-v22-2').then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `exportado e reimportado abre com o nome salvo (${resumo['Projeto']})`);
  confere(resumo['Paredes'] === '3', 'exportado e reimportado: mesmas paredes');

  // Apagar a cópia: some da lista e do OPFS.
  await irParaLista(pagina);
  // A cópia ficou aberta numa aba (Projetos não fecha): fechar a aba solta a posse, e aí dá para apagar.
  await fecharAba(pagina, 'exemplo-v22-2');
  const copia = await linhaDe(pagina, 'exemplo-v22-2');
  await copia.getByRole('button', { name: 'Apagar' }).click();
  await pagina.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 1, null, { timeout: 20_000 });
  confere(true, 'apagar: "exemplo-v22-2" sai da lista');
  const nomes = await nomesNoOpfs(pagina);
  confere(!nomes.some((n) => n.startsWith('exemplo-v22-2.')), `apagar: nenhum arquivo de "exemplo-v22-2" sobra no OPFS (${nomes.join(', ')})`);
  confere(nomes.includes('exemplo-v22.axarq'), 'apagar: o outro projeto continua no OPFS');
  await capturar(pagina, 'opfs-lista.png');
}, {});

// 2. Duas abas com o mesmo projeto: a segunda abre só para leitura e não consegue apagá-lo.
await bloco('duas abas', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await abrirPrimeiro(a);
  await resumoDaTela(a);
  confere((await contarRenomear(a)) === 1, 'aba A: pode renomear (é a dona do projeto)');

  const b = await paginaNova(contexto, erros);
  await abrirPrimeiro(b);
  await resumoDaTela(b);
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 20_000 });
  confere(true, 'aba B: aviso "aberto em outra janela" (só leitura)');
  confere((await contarRenomear(b)) === 0, 'aba B: sem renomear');
  confere((await b.locator('button:has-text("Salvar")').count()) === 0, 'aba B: sem salvar');
  confere((await b.locator('.resumo').count()) === 1, 'aba B: o projeto aparece mesmo assim');
  await capturar(b, 'opfs-so-leitura.png');

  // B fecha a aba dela (solta a posse de leitura): a lista deixa apagar, e o worker é quem recusa.
  await fecharAba(b, 'exemplo-v22');
  const linha = await linhaDe(b, 'exemplo-v22');
  await linha.getByRole('button', { name: 'Apagar' }).click();
  await b.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await b.waitForSelector('.erro:has-text("aberto em outra janela")', { timeout: 20_000 });
  confere(true, 'aba B: não apaga o projeto que a aba A tem aberto');
  confere((await nomesNoOpfs(b)).includes('exemplo-v22.axarq'), 'aba B: o arquivo continua no OPFS');
}, {});

// 3. O espelho velho: a aba B abriu o projeto antes de A salvar. Depois de A soltar, B abre e vê o
//    salvo, e o que B salva depois é visto pela aba C.
await bloco('espelho velho', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await abrirPrimeiro(a);
  await resumoDaTela(a);

  const b = await paginaNova(contexto, erros);
  await abrirPrimeiro(b);
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 20_000 });

  await renomearEEsperar(a, 'Obra A1');
  await a.click('header.barra-celular button.botao-salvar');
  await a.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { state: 'detached', timeout: 20_000 });
  await esperarRodape(a, 'Guardado só aqui');
  // A fecha a aba (solta a posse). "Projetos" não fecha, então é o "×" que libera o projeto.
  await fecharAba(a, 'exemplo-v22');

  // B fecha a aba dela e abre de novo: ganha a posse e carrega o que está no aparelho agora.
  await fecharAba(b, 'exemplo-v22');
  await abrirPrimeiro(b);
  const resumoB = await resumoDaTela(b);
  confere(resumoB['Projeto'] === 'Obra A1', `espelho velho: B abre com o salvo pela A (${resumoB['Projeto']})`);
  confere((await contarRenomear(b)) === 1, 'espelho velho: B agora pode salvar');
  await renomearEEsperar(b, 'Obra B2');
  await b.click('header.barra-celular button.botao-salvar');
  await b.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { state: 'detached', timeout: 20_000 });
  await esperarRodape(b, 'Guardado só aqui');
  await irParaLista(b);

  const c = await paginaNova(contexto, erros);
  await abrirPrimeiro(c);
  const resumoC = await resumoDaTela(c);
  confere(resumoC['Projeto'] === 'Obra B2', `espelho velho: a aba C vê o que B salvou (${resumoC['Projeto']})`);
  confere((await c.locator('section.recuperacao').count()) === 0, 'espelho velho: nenhuma alteração perdida (sem recuperação)');
}, {});

// 4. Importar o mesmo arquivo em duas abas: a segunda não sobrescreve a primeira.
await bloco('importar em duas abas', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  const b = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await importar(b, EXEMPLO);
  // A lista da aba A é atualizada por aviso entre abas, que pode chegar depois da leitura abaixo.
  // Espera até 10 s; se não chegar, a asserção abaixo falha como antes.
  await a
    .waitForFunction(
      (nomesEsperados) => {
        const textos = [...document.querySelectorAll('article.projeto h3')].map((h) => h.innerText);
        return nomesEsperados.every((n) => textos.includes(n));
      },
      ['exemplo-v22', 'exemplo-v22-2'],
      { timeout: 10_000 },
    )
    .catch(() => {});
  const nomes = await a.locator('article.projeto h3').allInnerTexts();
  confere(nomes.includes('exemplo-v22') && nomes.includes('exemplo-v22-2'), `importar em duas abas: dois projetos (${nomes.join(', ')})`);
  const noOpfs = await nomesNoOpfs(a);
  confere(
    noOpfs.includes('exemplo-v22.axarq') && noOpfs.includes('exemplo-v22-2.axarq'),
    `importar em duas abas: os dois arquivos no OPFS (${noOpfs.join(', ')})`,
  );
  await esperarRodape(b, 'Guardado só aqui');
  const texto = await b.locator('p.aviso[role=status]').innerText().catch(() => '');
  confere(texto.includes('já estava em uso'), `importar em duas abas: a segunda diz o nome novo ("${texto}")`);
}, {});

// 5. Nomes: NFD vira NFC, sem diferenciar maiúsculas e com limite em bytes.
await bloco('nomes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const decomposto = 'Move\u0301is Sa\u0303o Joa\u0303o.axarq';
  await importar(pagina, { name: decomposto, mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  const primeiro = await pagina.locator('article.projeto h3').first().innerText();
  confere(primeiro === 'Movéis-São-João', `nome NFD: vira NFC na lista (${primeiro})`);

  await importar(pagina, { name: 'exemplo-v22.axarq', mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  await importar(pagina, { name: 'EXEMPLO-V22.axarq', mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  const nomes = await pagina.locator('article.projeto h3').allInnerTexts();
  confere(nomes.includes('EXEMPLO-V22-2'), `nome livre sem diferenciar maiúsculas: "EXEMPLO-V22" ganha sufixo (${nomes.join(', ')})`);

  const longo = '𝒜'.repeat(60) + '.axarq';
  await importar(pagina, { name: longo, mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  const nomeLongo = (await pagina.locator('article.projeto h3').allInnerTexts()).find((n) => n.startsWith('𝒜'));
  confere(nomeLongo && Buffer.byteLength(nomeLongo) <= 80, `limite em bytes: o nome tem ${Buffer.byteLength(nomeLongo ?? '')} bytes`);
  await esperarRodape(pagina, 'Guardado só aqui');
}, {});

// 6. "Guardando…" de verdade: o worker atrasado mantém o aviso até as operações chegarem.
await bloco('guardando', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await esperarRodape(pagina, 'Guardado só aqui');
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);

  await testeDoWorker(pagina, { atrasoMs: 1500 });
  await renomearNaPagina(pagina, 'Obra Lenta');
  await esperarRodape(pagina, 'Guardando…', 3_000);
  confere(true, 'Guardando…: aparece logo depois de renomear (worker atrasado)');
  await esperarRodape(pagina, 'Guardado só aqui', 30_000);
  confere(true, 'Guardando… -> Guardado só aqui, quando o worker confirma');

  await pagina.click('header.barra-celular button.botao-salvar');
  await esperarRodape(pagina, 'Guardando…', 3_000);
  await capturar(pagina, 'opfs-guardando.png');
  confere(true, 'Guardando…: aparece ao salvar');
  await esperarRodape(pagina, 'Guardado só aqui', 40_000);
  await testeDoWorker(pagina, { atrasoMs: 0 });
}, {});

// 7. Falha de gravação injetada no worker: o salvar mostra erro, a exportação de emergência sai, e a
//    recarga deixa o projeto antigo com o diário (os passos) ou o novo, nunca o antigo sem os passos.
await bloco('falha ao salvar (o arquivo principal falha)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Falha');

  await testeDoWorker(pagina, { falharProxima: 1 });
  await pagina.click('header.barra-celular button.botao-salvar');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  confere(true, 'falha ao salvar: aviso forte "Não foi possível guardar neste aparelho"');
  confere((await pagina.locator('footer.rodape').innerText()).includes('Não foi possível guardar'), 'falha ao salvar: o rodapé também diz');
  await capturar(pagina, 'opfs-erro.png');

  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar agora")'),
  ]);
  const emergencia = await baixarBytes(download);
  confere(await ehZip(emergencia.bytes), 'falha ao salvar: "Exportar agora" entrega um .axarq');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `recarregar: o projeto antigo e o diário com o passo ("${titulo}")`);
  await pagina.click('button:has-text("Recuperar")');
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Falha', `recarregar: a alteração do diário volta (${resumo['Projeto']})`);
}, {});

// 7b. A falha vem depois do arquivo principal: o novo arquivo e o diário antigo. Recarregar mostra o
//     novo (o diário antigo fica guardado de lado, com aviso), sem perder nada.
await bloco('falha ao salvar (o diário falha)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Diario');

  await testeDoWorker(pagina, { falharProxima: 2 });
  await pagina.click('header.barra-celular button.botao-salvar');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Diario', `o diário falha: o arquivo novo é o que abre (${resumo['Projeto']})`);
  confere((await pagina.locator('section.recuperacao').count()) === 0, 'o diário falha: sem recuperação (o novo já tem tudo)');
  const aviso = await pagina.locator('.avisos').textContent().catch(() => '');
  confere(aviso.includes('ficaram guardadas neste aparelho'), `o diário falha: o diário antigo fica guardado com aviso ("${aviso}")`);
  confere(await pagina.locator('main.corpo > .avisos').isVisible(), 'o diário falha: o aviso está à vista na página');
}, {});

// 8. Falha do `move` (a troca do temporário pelo definitivo). Uma vez: o caminho de reserva apaga o
//    definitivo e tenta de novo, e o salvar dá certo. Duas: o temporário fica, e a abertura usa ele
//    e completa a troca.
await bloco('move', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);

  await renomearEEsperar(pagina, 'Obra Movida');
  await testeDoWorker(pagina, { falharMove: 1 });
  await pagina.click('header.barra-celular button.botao-salvar');
  await pagina.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { state: 'detached', timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só aqui');
  confere((await pagina.locator('.erro-forte').count()) === 0, 'move uma vez: o salvar dá certo (apaga e tenta de novo)');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  let resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Movida', `move uma vez: o salvo abre com o nome novo (${resumo['Projeto']})`);

  await renomearEEsperar(pagina, 'Obra Dupla');
  await testeDoWorker(pagina, { falharMove: 2 });
  await pagina.click('header.barra-celular button.botao-salvar');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Dupla', `move duas vezes: o temporário abre com o nome novo (${resumo['Projeto']})`);
  const aviso = await pagina.locator('.avisos').textContent().catch(() => '');
  confere(aviso.includes('cópia de reserva'), `move duas vezes: a abertura avisa que usou a reserva ("${aviso}")`);
  confere(await pagina.locator('main.corpo > .avisos').isVisible(), 'move duas vezes: o aviso está à vista na página');
  const nomes = await nomesNoOpfs(pagina);
  confere(nomes.includes('exemplo-v22.axarq') && !nomes.includes('exemplo-v22.axarq.tmp'), `move duas vezes: a troca foi completada (${nomes.join(', ')})`);
}, {});

// 8c. O `move` do diário falha duas vezes depois de os passos estarem guardados. Ao recarregar, a
//     recuperação ainda é oferecida com os dois passos (o temporário do diário vira o diário na posse),
//     ou o nome novo já está aplicado. Nunca o nome antigo sem a recuperação.
await bloco('move do diário duas vezes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Passo Um');
  await renomearEEsperar(pagina, 'Passo Dois');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 2 alterações não salvas/.test(titulo), `diário com 2 passos: a recuperação oferece os 2 ("${titulo}")`);

  await testeDoWorker(pagina, { falharMove: 2 });
  await pagina.click('button:has-text("Recuperar")');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  confere(true, 'move do diário duas vezes: a recuperação para com o aviso forte');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao, .resumo', { timeout: 30_000 });
  if ((await pagina.locator('section.recuperacao').count()) > 0) {
    const titulo2 = await pagina.locator('section.recuperacao h2').innerText();
    confere(/Há 2 alterações não salvas/.test(titulo2), `recarregar: a recuperação ainda tem os 2 passos ("${titulo2}")`);
    await pagina.click('button:has-text("Recuperar")');
  } else {
    confere(true, 'recarregar: sem recuperação, então o nome novo já tem de estar aplicado');
  }
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Passo Dois', `recarregar: o nome novo fica (${resumo['Projeto']})`);
}, {});

// 8d. Uma leitura (a lista, ao voltar aos projetos) atrás de uma gravação de 16,5 s: a leitura espera na
//     fila, sem prazo (só os pings), e a gravação termina sem aviso. Nenhum "Não foi possível guardar":
//     a gravação continua e chega ao aparelho.
await bloco('leitura atrasada não para a gravação', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { atrasoMs: 16_500 });
  await renomearNaPagina(pagina, 'Obra Lenta');
  await clicarProjetos(pagina);
  // A leitura da lista espera atrás da gravação. Na fila ela não tem prazo (o pedido só recebe ping, e o
  // pong diz que a gravação roda há menos de 60 s); a gravação termina em 16,5 s e a lista sai sem aviso.
  await pagina.waitForTimeout(16_000);
  const forte = await pagina.locator('.erro-forte').count();
  confere(forte === 0, 'leitura atrasada: nenhum aviso forte "Não foi possível guardar"');
  await esperarRodape(pagina, 'Guardado só aqui', 30_000);
  await testeDoWorker(pagina, { atrasoMs: 0 });
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  // O renomear não foi salvo: ao recarregar, a recuperação oferece a alteração, que chegou ao aparelho.
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `leitura atrasada: a alteração chegou ao diário (${titulo})`);
  await pagina.click('button:has-text("Recuperar")');
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Lenta', `leitura atrasada: a gravação chegou ao aparelho (${resumo['Projeto']})`);
}, {});

// 8e. Com a gravação parada e alterações só na memória, "Projetos" vai à lista sem perguntar, e a alteração
//     volta com a aba (a aba guarda o projeto em memória). "Recarregar" pede confirmação na tela, com
//     "Exportar agora" ao lado. "Cancelar" volta ao projeto aberto.
await bloco('saída com a gravação parada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  const confirmacao = 'Há alterações só na memória';

  await testeDoWorker(pagina, { falharProxima: 1 });
  await renomearNaPagina(pagina, 'Obra Parada');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');

  await clicarProjetos(pagina);
  await esperarLista(pagina);
  confere(!(await textoDoErroForte(pagina)).includes(confirmacao), 'Projetos com a gravação parada: vai à lista sem perguntar');
  await pagina.locator('button.projeto-aberto-nome').first().click();
  await pagina.waitForSelector('.resumo', { state: 'attached', timeout: 20_000 });
  const volta = await resumoDaTela(pagina);
  confere(volta['Projeto'] === 'Obra Parada', `voltar à aba: a alteração só na memória continua lá (${volta['Projeto']})`);
  await abrirListaDeAbertos(pagina);
  confere(
    (await pagina.getByRole('button', { name: 'exemplo-v22, alterações não salvas', exact: true }).count()) === 1,
    'voltar à aba: a lista dos abertos mostra o "•" da alteração não salva',
  );
  await pagina.locator('header.barra-celular button.nome-do-projeto').click(); // fecha a lista, que fica por cima do aviso
  // Mais forte que antes: o aviso forte continua na tela com o "Exportar agora", porque a alteração segue só
  // na memória (ir à lista não a tirou dali).
  confere(
    (await pagina.locator('.erro-forte button:has-text("Exportar agora")').count()) === 1,
    'voltar à aba: o aviso forte continua com "Exportar agora" (a alteração segue só na memória)',
  );

  await pagina.locator('.erro-forte button:has-text("Recarregar")').click();
  await esperarErroForte(pagina, confirmacao, 5_000);
  confere(true, 'Recarregar pede confirmação na tela');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte .confirmar button:has-text("Exportar agora")'),
  ]);
  confere(await ehZip((await baixarBytes(download)).bytes), 'confirmação: "Exportar agora" ao lado entrega o .axarq');
  await pagina.locator('.erro-forte button:has-text("Cancelar")').click();
  confere(!(await textoDoErroForte(pagina)).includes(confirmacao), 'Cancelar: a confirmação some');

  await pagina.locator('.erro-forte button:has-text("Recarregar")').click();
  await esperarErroForte(pagina, confirmacao, 5_000);
  confere(true, 'Recarregar com a gravação parada: pede confirmação');
  await pagina.locator('.erro-forte button:has-text("Sair sem exportar")').click();
  await esperarLista(pagina);
  confere(true, '"Sair sem exportar" recarrega a página');
}, {});

// 8f. A posse falha depois de concedida: a aba solta o lock, e outra aba abre o projeto para escrever.
await bloco('posse que falha depois de concedida', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await testeDoWorker(pagina, { falharPosse: 1 });
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('p.erro[role="alert"]', { timeout: 30_000 });
  confere(true, 'posse que falha: a lista mostra o erro');

  const outra = await paginaNova(contexto, erros);
  await abrirPrimeiro(outra);
  await outra.waitForSelector('.resumo', { state: 'attached', timeout: 30_000 });
  const so_leitura = await outra.locator('p.aviso:has-text("só leitura")').count();
  confere(so_leitura === 0, 'posse que falha: a outra aba abre com a posse de escrita (o lock foi solto)');
}, {});

// 8g. Só o temporário de uma troca existe (o definitivo sumiu): a lista mostra o projeto e exporta o
//     temporário, a cópia de reserva. Abrir o projeto completa a troca.
await bloco('exportar a cópia de reserva', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await pagina.evaluate(async () => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    const bytes = await (await (await pasta.getFileHandle('exemplo-v22.axarq')).getFile()).arrayBuffer();
    const escrita = await (await pasta.getFileHandle('exemplo-v22.axarq.tmp', { create: true })).createWritable();
    await escrita.write(bytes);
    await escrita.close();
    await pasta.removeEntry('exemplo-v22.axarq');
  });
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    (await linhaDe(pagina, 'exemplo-v22')).getByRole('button', { name: 'Exportar' }).click(),
  ]);
  confere(await ehZip((await baixarBytes(download)).bytes), 'só o temporário: a lista exporta a cópia de reserva (um .axarq)');
  const aviso = await pagina.locator('p[role="status"]').innerText().catch(() => '');
  confere(aviso.includes('cópia de reserva'), `só o temporário: a tela diz que exportou a reserva ("${aviso}")`);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  const nomes = await nomesNoOpfs(pagina);
  confere(nomes.includes('exemplo-v22.axarq') && !nomes.includes('exemplo-v22.axarq.tmp'), `só o temporário: abrir completa a troca (${nomes.join(', ')})`);
}, {});

// 9. Apagar leva junto o temporário e as cópias do diário; "Voltar à lista" deixa o diário como estava.
await bloco('apagar e voltar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await escreverNoOpfs(pagina, 'exemplo-v22.axarq.tmp', 'sobra de uma troca');
  await escreverNoOpfs(pagina, 'exemplo-v22.recuperacao.outra-gravacao.2026-01-01T00-00-00-1', 'copia');
  await irParaLista(pagina);
  await (await linhaDe(pagina, 'exemplo-v22')).getByRole('button', { name: 'Apagar' }).click();
  await pagina.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 0, null, { timeout: 20_000 });
  const nomes = await nomesNoOpfs(pagina);
  confere(!nomes.some((n) => n.startsWith('exemplo-v22')), `apagar: nada do projeto sobra (temporário e cópias incluídos): ${nomes.join(', ')}`);

  // Voltar à lista na recuperação.
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Volta');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  await pagina.click('button:has-text("Voltar à lista")');
  await esperarLista(pagina);
  confere(true, 'recuperação: "Voltar à lista" leva à lista');
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  confere(true, 'recuperação: voltar não mexe no diário (a recuperação continua oferecida)');
}, {});

// 10. O worker não sobe (404) ou não responde (prazo): a tela diz e oferece recarregar.
await bloco('worker não sobe', async (contexto, erros) => {
  await contexto.route(ROTA_WORKER, (rota) => rota.fulfill({ status: 404, contentType: 'text/plain', body: 'nao encontrado' }));
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarErroForte(pagina, 'Não foi possível preparar o armazenamento', 30_000);
  confere(true, 'worker 404: a tela diz que não foi possível preparar o armazenamento');
  confere((await pagina.locator('.erro-forte button:has-text("Recarregar")').count()) === 1, 'worker 404: oferece "Recarregar"');
}, { contexto: { serviceWorkers: 'block' }, errosEsperados: true });

// 10b. Aba privada do Safari: sem OPFS, o WebKit rejeita getDirectory com UnknownError. A tela diz para
//      abrir o endereço numa aba normal, sem o texto cru do navegador, e oferece "Recarregar".
await bloco('aba privada do Safari', async (contexto, erros) => {
  await contexto.route(ROTA_WORKER, async (rota) => {
    const original = await rota.fetch();
    await rota.fulfill({
      response: original,
      body: "navigator.storage.getDirectory = () => Promise.reject(new DOMException('The operation failed for an unknown transient reason (e.g. out of memory).', 'UnknownError'));\n" + (await original.text()),
    });
  });
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarErroForte(pagina, 'aba privada', 30_000);
  const texto = await textoDoErroForte(pagina);
  confere(texto.includes('Abra este mesmo endereço numa aba normal'), 'aba privada: a tela manda abrir o endereço numa aba normal');
  confere(!texto.includes('unknown transient reason'), 'aba privada: o texto cru do navegador não aparece');
  confere((await pagina.locator('.erro-forte button:has-text("Recarregar")').count()) === 1, 'aba privada: oferece "Recarregar"');
  const rodape = await pagina.locator('footer.rodape').first().textContent({ timeout: 5_000 }).catch(() => null);
  confere(rodape !== null && rodape.trim() === '', `aba privada: o rodapé não diz "Guardado" quando nada foi guardado (${JSON.stringify(rodape)})`);
  confere(await pagina.locator('header.barra input[type="file"]').isDisabled(), 'aba privada: o botão "Abrir projetos (.axarq)" está desabilitado');
}, { contexto: { serviceWorkers: 'block' }, errosEsperados: true });

await bloco('worker sem resposta', async (contexto, erros) => {
  await contexto.route(ROTA_WORKER, (rota) =>
    rota.fulfill({ status: 200, contentType: 'text/javascript', body: 'self.onmessage = () => {};' }),
  );
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  const inicio = Date.now();
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarErroForte(pagina, 'não respondeu a tempo', 40_000);
  const decorrido = Date.now() - inicio;
  confere(decorrido >= 9_000 && decorrido < 30_000, `worker sem resposta: a tela desiste no prazo (${Math.round(decorrido / 1000)} s)`);
}, { contexto: { serviceWorkers: 'block' }, errosEsperados: true });

// 11. O worker morre depois de carregar: o mesmo aviso forte, e o que estava guardado sai pela
//     exportação de emergência.
await bloco('worker morre', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { morrer: true });
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho', 30_000);
  confere(true, 'worker morreu: o aviso forte aparece');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar agora")'),
  ]);
  confere(await ehZip((await baixarBytes(download)).bytes), 'worker morreu: "Exportar agora" entrega o .axarq');
}, { errosEsperados: true });

// Salvar e espera a gravação aparecer como "Guardando…" (ela foi para a fila; o aparelho ainda não confirmou).
async function renomearESalvar(pagina, nome) {
  await renomearNaPagina(pagina, nome);
  await pagina.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { timeout: 20_000 });
  await pagina.click('header.barra-celular button.botao-salvar');
  await esperarRodape(pagina, 'Guardando…', 5_000);
}

// 12. Nove operações seguidas (três renomeações, cada uma com o salvar), cada uma atrasada 2 s: 18 s no
//     total, contando as nove juntas. O fechar espera o aparelho confirmar tudo; a conta é de 18 s, e o
//     teste só exige 17 s (folga de 1 s). O limite de espera é 60 s. O prazo do sincronizar conta a partir
//     de quando o worker o tira da fila, então a aba fecha sem aviso e o último salvo é o que volta.
await bloco('gravacoes seguidas com atraso: o prazo conta da fila', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { atrasoMs: 2000 });
  for (const nome of ['Atraso Um', 'Atraso Dois', 'Atraso Tres']) await renomearESalvar(pagina, nome);
  const inicio = Date.now();
  await abrirListaDeAbertos(pagina);
  await pagina.getByRole('button', { name: 'Fechar exemplo-v22', exact: true }).click();
  await esperarFechada(pagina, 'exemplo-v22', 60_000);
  const decorrido = Date.now() - inicio;
  confere(decorrido >= 17_000, `nove operações de 2 s: o fechar esperou o aparelho (${Math.round(decorrido / 1000)} s)`);
  confere(!(await pagina.locator('body').innerText()).includes('não foi fechado'), 'nove operações de 2 s: nenhum aviso "não foi fechado"');
  await testeDoWorker(pagina, { atrasoMs: 0 });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Atraso Tres', `nove operações de 2 s: o último salvo é o que abre (${resumo['Projeto']})`);
}, {});

// 13. Worker morto em silêncio (o navegador o encerra sem disparar `onerror`): a aba que espera o aparelho
//     desiste em até 17 s (15 nominais: 10 s sem pong, contados do primeiro ping), com o aviso. As gravações foram para um worker que não existe mais.
await bloco('worker morto em silencio', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await pagina.evaluate(() => window.__workers.at(-1).terminate());
  await renomearESalvar(pagina, 'Obra Morta');
  const inicio = Date.now();
  await abrirListaDeAbertos(pagina);
  await pagina.getByRole('button', { name: 'Fechar exemplo-v22', exact: true }).click();
  await pagina.waitForFunction(() => document.body.innerText.includes('não respondeu a tempo'), null, { timeout: 30_000 });
  const decorrido = Date.now() - inicio;
  confere(decorrido <= 17_000, `worker morto: o aviso sai em ${Math.round(decorrido / 1000)} s (até 17 s)`);
  confere((await pagina.locator('body').innerText()).includes('não foi fechado'), 'worker morto: a aba diz que não foi fechada');
}, { errosEsperados: true });

// 14. Operação presa: a próxima gravação nunca termina. O fechar espera atrás dela; o pong diz há quanto ela
//     roda, e a página desiste quando passa do limite. O limite de 3 s vale só para este teste (mensagem de
//     teste), e o padrão de 60 s continua no código.
await bloco('operacao presa: o limite conta so a parada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { prenderProxima: 1, limiteOcupadoMs: 3000 });
  await renomearESalvar(pagina, 'Obra Presa');
  const inicio = Date.now();
  await abrirListaDeAbertos(pagina);
  await pagina.getByRole('button', { name: 'Fechar exemplo-v22', exact: true }).click();
  await pagina.waitForFunction(() => document.body.innerText.includes('parado há mais de um minuto'), null, { timeout: 30_000 });
  const decorrido = Date.now() - inicio;
  confere(decorrido >= 3_000 && decorrido <= 15_000, `operacao presa: o fechar desiste depois do limite (${Math.round(decorrido / 1000)} s)`);
  confere((await pagina.locator('body').innerText()).includes('não foi fechado'), 'operacao presa: a aba diz que não foi fechada');
}, { errosEsperados: true });

// 15. Ping com a fila ocupada: o worker responde na hora, fora da fila, e diz há quanto a gravação roda.
await bloco('ping com a fila ocupada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { atrasoMs: 4000 });
  await renomearNaPagina(pagina, 'Obra Ocupada');
  await esperarRodape(pagina, 'Guardando…', 3_000);
  await pagina.waitForTimeout(500);
  const pong = await pagina.evaluate(() => new Promise((ok) => {
    const worker = window.__workers.at(-1);
    const inicio = performance.now();
    const ouvir = (evento) => {
      if (evento.data?.tipo !== 'pong' || evento.data.id !== 424242) return;
      worker.removeEventListener('message', ouvir);
      ok({ tempo: performance.now() - inicio, ocupado: evento.data.ocupadoHaMs });
    };
    worker.addEventListener('message', ouvir);
    worker.postMessage({ tipo: 'ping', id: 424242 });
    setTimeout(() => ok(null), 3_000);
  }));
  confere(pong !== null && pong.tempo < 1_000, `ping com a fila ocupada: o pong vem na hora (${pong ? Math.round(pong.tempo) : 'sem pong'} ms)`);
  confere(pong !== null && pong.ocupado > 0, `ping: o pong diz que a gravação roda há ${pong?.ocupado} ms`);
  await esperarRodape(pagina, 'Guardado só aqui', 20_000);
  await testeDoWorker(pagina, { atrasoMs: 0 });
}, {});

// 16. Pedido curto não manda ping: um sincronizar que espera menos de 5 s na fila não gera nenhum. A
//     gravação atrasada em 800 ms; a espera é medida, e o teste exige que tenha ficado abaixo de 5 s.
await bloco('pedido curto nao manda ping', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await pagina.evaluate(() => {
    const worker = window.__workers.at(-1);
    window.__enviados = [];
    const enviar = worker.postMessage.bind(worker);
    worker.postMessage = (...args) => {
      window.__enviados.push(args[0]?.tipo);
      return enviar(...args);
    };
  });
  await testeDoWorker(pagina, { atrasoMs: 800 });
  await renomearESalvar(pagina, 'Obra Curta');
  const inicio = Date.now();
  await abrirListaDeAbertos(pagina);
  await pagina.getByRole('button', { name: 'Fechar exemplo-v22', exact: true }).click();
  await esperarFechada(pagina, 'exemplo-v22', 20_000);
  const decorrido = Date.now() - inicio;
  const enviados = await pagina.evaluate(() => window.__enviados);
  confere(enviados.includes('sincronizar'), 'pedido curto: o sincronizar foi enviado');
  confere(decorrido < 5_000, `pedido curto: o fechar ficou abaixo de 5 s na fila (${decorrido} ms)`);
  confere(!enviados.includes('ping'), `pedido curto: nenhum ping (enviados: ${[...new Set(enviados)].join(', ')})`);
  await testeDoWorker(pagina, { atrasoMs: 0 });
}, {});

// 17. Suspensão: o iPad dorme no meio de uma gravação (o relógio do worker dá um salto de 90 s). O pong não
//     pode dizer que a gravação está parada: o tempo dormido não conta (pulsos de 1 s, no máximo 2 s por vez).
await bloco('suspensao: o tempo dormido nao conta como parado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { atrasoMs: 4000 });
  await renomearNaPagina(pagina, 'Obra Dormida');
  await esperarRodape(pagina, 'Guardando…', 3_000);
  await testeDoWorker(pagina, { saltarRelogioMs: 90_000 });
  await pagina.waitForTimeout(1_500);
  const pong = await pagina.evaluate(() => new Promise((ok) => {
    const worker = window.__workers.at(-1);
    const ouvir = (evento) => {
      if (evento.data?.tipo !== 'pong' || evento.data.id !== 434343) return;
      worker.removeEventListener('message', ouvir);
      ok({ ocupado: evento.data.ocupadoHaMs });
    };
    worker.addEventListener('message', ouvir);
    worker.postMessage({ tipo: 'ping', id: 434343 });
    setTimeout(() => ok(null), 3_000);
  }));
  confere(pong !== null && pong.ocupado > 0, `suspensao: a gravação ainda roda (pong: ${pong?.ocupado} ms)`);
  confere(pong !== null && pong.ocupado < 10_000, `suspensao: o pong não conta o tempo dormido (${pong?.ocupado} ms, salto de 90 s)`);
  await esperarRodape(pagina, 'Guardado só aqui', 30_000);
  confere(!(await pagina.locator('body').innerText()).includes('parado'), 'suspensao: nenhum aviso de armazenamento parado');
  await testeDoWorker(pagina, { atrasoMs: 0 });
}, {});

// 18. Posse atrasada que vence: a aba B pega o lock e a posse demora 70 s. O prazo da posse é de 60 s, contado
//     de quando o worker começa; a página confere a cada 5 s, então desiste no tique de 65 s. Ela manda
//     `desistir`, e o worker solta a posse nesse momento. A aba C abre o projeto para escrever, em vez de
//     ficar só de leitura por causa da posse presa (sem `desistir`, a posse só voltaria aos 70 s, e nunca
//     para a aba C, que a pediria antes).
await bloco('posse atrasada que vence: a outra janela escreve depois', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await abrirPrimeiro(a);
  await resumoDaTela(a);
  await fecharAba(a, 'exemplo-v22');

  const b = await paginaNova(contexto, erros);
  await testeDoWorker(b, { atrasoPosseMs: 70_000 });
  await abrirPrimeiro(b);
  await b.waitForFunction(() => document.body.innerText.includes('não respondeu a tempo'), null, { timeout: 90_000 });
  confere(true, 'posse atrasada: a aba B desiste no prazo da posse (60 s, no tique de 65 s)');

  const c = await paginaNova(contexto, erros);
  await abrirPrimeiro(c);
  await c.waitForSelector('.resumo', { state: 'attached', timeout: 30_000 });
  confere((await c.locator('p.aviso:has-text("só leitura")').count()) === 0, 'posse atrasada: a aba C abre com a posse de escrita (B desistiu)');
  confere((await contarRenomear(c)) === 1, 'posse atrasada: a aba C pode renomear');
}, {});

// Os nomes das travas (Web Locks) que o navegador segura agora nesta origem: é o que vale de verdade.
async function travasSeguradas(pagina) {
  return pagina.evaluate(async () => (await navigator.locks.query()).held.map((trava) => trava.name));
}

// Manda uma mensagem direto ao worker da página, sem passar pela tela.
async function mandarAoWorker(pagina, mensagem) {
  await pagina.evaluate((m) => window.__workers.at(-1).postMessage(m), mensagem);
}

// Guarda, daqui em diante, todas as mensagens que o worker da página manda (em `window.__mensagens`).
async function gravarMensagensDoWorker(pagina) {
  await pagina.evaluate(() => {
    window.__mensagens = [];
    window.__workers.at(-1).addEventListener('message', (evento) => window.__mensagens.push(evento.data));
  });
}

// Espera o worker responder ao pedido `id` com `tipo`, olhando as mensagens gravadas (assim a resposta que
// chegou antes da espera também conta). `null` se não respondeu no limite.
async function esperarResposta(pagina, id, tipo, limiteMs = 15_000) {
  return pagina.evaluate(
    ({ id, tipo, limiteMs }) =>
      new Promise((ok) => {
        const inicio = performance.now();
        const olhar = () => {
          const achada = window.__mensagens.find((m) => m?.id === id && m?.tipo === tipo);
          if (achada) return ok(achada);
          if (performance.now() - inicio >= limiteMs) return ok(null);
          setTimeout(olhar, 50);
        };
        olhar();
      }),
    { id, tipo, limiteMs },
  );
}

// 19. `desistir` só solta o que o próprio pedido pegou. Os pedidos vão direto ao worker, com ids altos
//     (900000 para cima), e a trava é conferida no navigator.locks.query().
//     (a) uma reserva pega `livre-x` (exemplo-v22 está aberto nesta aba): o desistir solta `livre-x` e deixa
//         `exemplo-v22`, que é de outro pedido;
//     (b) uma posse de exemplo-v22 (já aberto) atrasada: o desistir no meio não solta a trava dele;
//     (c) uma posse na fila atrás de uma gravação de 3 s: o desistir faz o pedido nem começar (nenhum
//         `comecou` dele, nenhuma trava).
await bloco('desistir so solta o que o pedido pegou', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await gravarMensagensDoWorker(pagina);

  // (a)
  await mandarAoWorker(pagina, { tipo: 'reservar', id: 900001, candidatos: ['exemplo-v22', 'livre-x'] });
  const reservado = await esperarResposta(pagina, 900001, 'reservado');
  confere(reservado?.base === 'livre-x', `desistir (a): a reserva pegou livre-x (${reservado?.base})`);
  const antes = await travasSeguradas(pagina);
  confere(antes.includes('axiordos:livre-x'), 'desistir (a): antes do desistir, livre-x está presa');
  await mandarAoWorker(pagina, { tipo: 'desistir', id: 900001 });
  await pagina.waitForTimeout(300);
  const depois = await travasSeguradas(pagina);
  confere(!depois.includes('axiordos:livre-x'), 'desistir (a): depois do desistir, livre-x foi solta');
  confere(depois.includes('axiordos:exemplo-v22'), 'desistir (a): exemplo-v22 (aberto, de outro pedido) segue presa');

  // (b)
  await testeDoWorker(pagina, { atrasoPosseMs: 3000 });
  await mandarAoWorker(pagina, { tipo: 'posse', id: 900002, base: 'exemplo-v22', carregar: false });
  await pagina.waitForTimeout(800);
  await mandarAoWorker(pagina, { tipo: 'desistir', id: 900002 });
  await pagina.waitForTimeout(3000);
  confere(
    (await travasSeguradas(pagina)).includes('axiordos:exemplo-v22'),
    'desistir (b): a posse atrasada de exemplo-v22 não solta a trava que a aba já tinha',
  );
  await testeDoWorker(pagina, { atrasoPosseMs: 0 });

  // (c)
  await testeDoWorker(pagina, { atrasoMs: 3000 });
  await mandarAoWorker(pagina, { tipo: 'op', n: 910, operacao: 'apagar', nome: 'nao-existe.axarq' });
  await mandarAoWorker(pagina, { tipo: 'posse', id: 900003, base: 'fila-y', carregar: false });
  await mandarAoWorker(pagina, { tipo: 'desistir', id: 900003 });
  await pagina.waitForTimeout(4000);
  await testeDoWorker(pagina, { atrasoMs: 0 });
  const mensagens = await pagina.evaluate(() => window.__mensagens);
  confere(mensagens.some((m) => m.tipo === 'feito' && m.n === 910), 'desistir (c): a gravação da frente terminou');
  confere(!mensagens.some((m) => m.id === 900003), 'desistir (c): a posse na fila não começou nem respondeu (nenhum comecou)');
  confere(!(await travasSeguradas(pagina)).includes('axiordos:fila-y'), 'desistir (c): nenhuma trava para fila-y');
}, {});

// 20. `desistir` no meio da promoção de temporários: o `move` roda com a posse, e a trava só sai depois dele.
//     O temporário do projeto `promo-x` existe sem o definitivo, então a posse com `carregar` o promove; a
//     mensagem de teste `atrasoPromocaoMs` segura o move, e o desistir chega antes de ele terminar.
await bloco('desistir no meio da promocao: a trava fica ate o move acabar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await escreverNoOpfs(pagina, 'promo-x.axarq.tmp', 'conteudo do temporario');
  await testeDoWorker(pagina, { atrasoPromocaoMs: 3000 });
  await mandarAoWorker(pagina, { tipo: 'posse', id: 920001, base: 'promo-x', carregar: true });
  await pagina.waitForTimeout(800);
  await mandarAoWorker(pagina, { tipo: 'desistir', id: 920001 });
  await pagina.waitForTimeout(500);
  confere(
    (await travasSeguradas(pagina)).includes('axiordos:promo-x'),
    'promocao: o desistir no meio do move não solta a trava (ainda promovendo)',
  );
  await pagina.waitForTimeout(3500);
  confere(
    !(await travasSeguradas(pagina)).includes('axiordos:promo-x'),
    'promocao: a trava é solta quando o move acaba',
  );
  const nomes = await nomesNoOpfs(pagina);
  confere(nomes.includes('promo-x.axarq') && !nomes.includes('promo-x.axarq.tmp'), `promocao: o temporário virou o definitivo (${nomes.join(', ')})`);
  await testeDoWorker(pagina, { atrasoPromocaoMs: 0 });
}, {});

// 21. `reservar` que falha depois de pegar a trava do candidato (mensagem de teste `falharReserva`): a trava
//     volta, e não fica presa nesta aba.
await bloco('reservar que falha depois de pegar a posse: a trava nao fica presa', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await gravarMensagensDoWorker(pagina);
  await testeDoWorker(pagina, { falharReserva: 1 });
  await mandarAoWorker(pagina, { tipo: 'reservar', id: 930001, candidatos: ['reserva-w'] });
  const falha = await esperarResposta(pagina, 930001, 'falha');
  confere(falha !== null, 'reservar com falha: o worker responde falha');
  await pagina.waitForTimeout(300);
  confere(
    !(await travasSeguradas(pagina)).includes('axiordos:reserva-w'),
    'reservar com falha: a trava do candidato foi solta',
  );
}, {});

// 22. Nome com acento (NFD) e o mesmo projeto: dois arquivos "Móveis João" dão dois projetos (o segundo com
//     "-2"), o primeiro fica intacto; salvar e recarregar abrem o salvo; apagar um não leva o outro.
//     O worker servido aqui tem a imitação NFD (ver IMITACAO_NFD).
await bloco('nome com acento: NFD e NFC sao o mesmo projeto', async (contexto, erros) => {
  await contexto.route(ROTA_WORKER, async (rota) => {
    const original = await rota.fetch();
    await rota.fulfill({ response: original, body: IMITACAO_NFD + (await original.text()) });
  });
  const pagina = await paginaNova(contexto, erros);
  const decomposto = 'Mo\u0301veis Joa\u0303o.axarq';
  const bytes = await readFile(EXEMPLO);
  await importar(pagina, { name: decomposto, mimeType: 'application/octet-stream', buffer: bytes });
  const primeiro = 'Móveis-João';
  confere((await pagina.locator('article.projeto h3').allInnerTexts()).includes(primeiro), `acento: o NFD vira "${primeiro}" na lista`);
  const hashPrimeiro = await hashNoOpfs(pagina, `${primeiro}.axarq`.normalize('NFC'));

  await importar(pagina, { name: 'Móveis João.axarq', mimeType: 'application/octet-stream', buffer: bytes });
  const nomes = await pagina.locator('article.projeto h3').allInnerTexts();
  confere(nomes.filter((n) => n.startsWith('Móveis-João')).length === 2 && nomes.includes('Móveis-João-2'), `acento: o homônimo vira "Móveis-João-2" (${nomes.join(', ')})`);
  confere((await hashNoOpfs(pagina, `${primeiro}.axarq`.normalize('NFC'))) === hashPrimeiro, 'acento: o primeiro arquivo ficou intacto');

  await linhaDe(pagina, primeiro).then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Acento');
  await pagina.click('header.barra-celular button.botao-salvar');
  await pagina.waitForSelector('header.barra-celular button.botao-salvar[aria-label="Salvar alterações"]', { state: 'detached', timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só aqui');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await linhaDe(pagina, primeiro).then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Acento', `acento: recarregar e abrir mostra o salvo (${resumo['Projeto']})`);
  await irParaLista(pagina);

  const copia = await linhaDe(pagina, 'Móveis-João-2');
  await copia.getByRole('button', { name: 'Apagar' }).click();
  await pagina.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 1, null, { timeout: 20_000 });
  const depois = await pagina.locator('article.projeto h3').allInnerTexts();
  confere(depois.length === 1 && depois[0] === primeiro, `acento: apagar um não leva o outro (${depois.join(', ')})`);
  const noOpfs = await nomesNoOpfs(pagina);
  confere(noOpfs.some((n) => n.startsWith(`${primeiro}.axarq`.normalize('NFC'))) && !noOpfs.some((n) => n.startsWith('Móveis-João-2.')), `acento: só os arquivos de "Móveis-João-2" saem do OPFS (${noOpfs.join(', ')})`);

  // "Novo projeto" digitado decomposto, com o homônimo guardado ("Móveis-João" já existe): vira "Móveis-João-2"
  // (o nome digitado passa por NFC na página, ver criar_projeto). O homônimo fica como estava.
  await irParaLista(pagina);
  const homonimoAntes = await hashNoOpfs(pagina, `${primeiro}.axarq`.normalize('NFC'));
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  await pagina.locator('section.novo-projeto input.campo').fill('Mo\u0301veis-Joa\u0303o');
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  const depoisNovo = (await nomesNoOpfs(pagina)).map((n) => n.normalize('NFC'));
  confere(depoisNovo.includes('Móveis-João-2.axarq'), `acento: "Novo projeto" decomposto vira "Móveis-João-2" (${depoisNovo.join(', ')})`);
  confere((await hashNoOpfs(pagina, `${primeiro}.axarq`.normalize('NFC'))) === homonimoAntes, 'acento: o Novo projeto não mexe no homônimo');

  // Um temporário com acento (nome NFC, como o app grava; o worker de teste lista em NFD): abre e promove.
  await irParaLista(pagina);
  await escreverBytesNoOpfs(pagina, 'M\u00f3veis-Sol.axarq.tmp', bytes);
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  const comSol = await pagina.locator('article.projeto h3').allInnerTexts();
  confere(comSol.includes('Móveis-Sol'), `acento: o temporário com acento aparece como "Móveis-Sol" (${comSol.join(', ')})`);
  await linhaDe(pagina, 'Móveis-Sol').then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  await resumoDaTela(pagina);
  const comSolNoOpfs = (await nomesNoOpfs(pagina)).map((n) => n.normalize('NFC'));
  confere(
    comSolNoOpfs.includes('Móveis-Sol.axarq') && !comSolNoOpfs.includes('Móveis-Sol.axarq.tmp'),
    `acento: abrir o temporário com acento completa a troca (${comSolNoOpfs.join(', ')})`,
  );
}, {});

// 23. Escrita curta: o aparelho grava só parte (sem espaço). O salvar mostra o aviso forte; o `.axarq` antigo
//     fica inteiro; o temporário cortado não vira o definitivo; recarregar abre o projeto com a alteração
//     do diário (a recuperação).
await bloco('escrita curta: o aparelho grava so parte', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Curta');
  const hashAntes = await hashNoOpfs(pagina, 'exemplo-v22.axarq');

  await testeDoWorker(pagina, { escritaCurta: 1 });
  await pagina.click('header.barra-celular button.botao-salvar');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  confere(true, 'escrita curta: o salvar mostra o aviso forte');
  confere((await hashNoOpfs(pagina, 'exemplo-v22.axarq')) === hashAntes, 'escrita curta: o .axarq antigo ficou inteiro');
  confere(!(await nomesNoOpfs(pagina)).includes('exemplo-v22.axarq.tmp'), 'escrita curta: o temporário cortado foi apagado (não vira o definitivo)');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `escrita curta: recarregar abre a versão anterior com a recuperação ("${titulo}")`);
  await pagina.click('button:has-text("Recuperar")');
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Curta', `escrita curta: a alteração volta pela recuperação (${resumo['Projeto']})`);
  confere(resumo['Paredes'] === '3', `escrita curta: o projeto abre inteiro (paredes ${resumo['Paredes']})`);
}, {});

// 23b. Escrita curta no diário (o acrescentar): o passo cortado sai com o aviso forte, e o diário volta ao
//      tamanho de antes (o acrescentar desfaz o pedaço). Recarregar oferece só o passo bom (o de antes da
//      falha) e abre com ele, sem o passo cortado.
await bloco('escrita curta no diario: o acrescentar desfaz o pedaço', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  const original = (await resumoDaTela(pagina))['Projeto'];
  // Um passo bom antes: o diário existe e tem conteúdo a conservar.
  await renomearEEsperar(pagina, 'Obra Diario Um');
  const diarioAntes = await hashDosRecuperacoes(pagina);
  confere(diarioAntes.length > 0, `diário com escrita curta: o diário existe antes da falha (${diarioAntes.length})`);

  await testeDoWorker(pagina, { escritaCurta: 1 });
  await renomearNaPagina(pagina, 'Obra Diario Curto');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  confere(true, 'diário com escrita curta: o aviso forte aparece');
  // Sem recarregar: o .recuperacao tem o mesmo conteúdo de antes (o acrescentar desfez o pedaço).
  const diarioDepois = await hashDosRecuperacoes(pagina);
  confere(
    JSON.stringify(diarioDepois) === JSON.stringify(diarioAntes),
    `diário com escrita curta: o .recuperacao fica igual à falha (antes ${diarioAntes.join(' | ')}; depois ${diarioDepois.join(' | ')})`,
  );

  // Recarregar: o passo bom ("Obra Diario Um") continua no diário e é oferecido; o passo cortado não está.
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `diário com escrita curta: recarregar oferece só o passo bom (${titulo})`);
  await pagina.click('button:has-text("Recuperar")');
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Diario Um', `diário com escrita curta: abre com o passo bom e sem o cortado (${resumo['Projeto']}, era ${original})`);
}, {});

// 24. A pasta do OPFS: uma falha ao obtê-la não fica guardada. Só a operação que falhou erra; a seguinte
//     (a própria pasta, pedida de novo) funciona. Com a promessa guardada, toda operação seguinte falharia.
await bloco('pasta do OPFS: uma falha nao fica guardada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await gravarMensagensDoWorker(pagina);

  await testeDoWorker(pagina, { falharPasta: 1 });
  await mandarAoWorker(pagina, { tipo: 'listar', id: 920001 });
  const primeira = await esperarResposta(pagina, 920001, 'falha');
  confere(primeira !== null, 'pasta: a operação com a falha responde falha');
  await mandarAoWorker(pagina, { tipo: 'listar', id: 920002 });
  const segunda = await esperarResposta(pagina, 920002, 'listado');
  confere(segunda !== null, 'pasta: a operação seguinte recebe a pasta de novo (listado)');
  confere(segunda?.arquivos?.some((a) => a.nome === 'exemplo-v22.axarq'), 'pasta: a listagem seguinte traz o projeto');
}, {});

// 25. Temporário bom que ninguém reescreve (a queda antes do move). Com a troca recusada duas vezes, o erro é o da
//     troca, e não o da escrita curta (que, se rodasse, cortaria o temporário): a cópia inteira sobrevive. Depois de
//     recarregar, a promoção recusada uma vez deixa a cópia (em .tmp ou .axarq), e a abertura seguinte completa a troca.
await bloco('temporario bom: a troca nao reescreve a unica copia', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const bytes = await readFile(EXEMPLO);
  const hashBom = sha256Texto(bytes);
  await escreverBytesNoOpfs(pagina, 'obra.axarq.tmp', bytes);
  await gravarMensagensDoWorker(pagina);

  await testeDoWorker(pagina, { falharMove: 2, escritaCurta: 1 });
  await gravarPeloWorker(pagina, 930001, 'obra.axarq', bytes);
  const resposta = await esperarOperacao(pagina, 930001);
  confere(
    resposta?.tipo === 'erro' && /move recusado/.test(resposta.mensagem),
    `temporario bom: a troca recusada duas vezes responde o erro da troca (${resposta?.mensagem ?? 'sem resposta'})`,
  );
  confere((await hashNoOpfs(pagina, 'obra.axarq.tmp')) === hashBom, 'temporario bom: o temporário inteiro sobrevive à troca recusada');
  confere(!(await nomesNoOpfs(pagina)).includes('obra.axarq'), 'temporario bom: ainda sem definitivo (a troca não completou)');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await testeDoWorker(pagina, { falharMove: 1 });
  await linhaDe(pagina, 'obra').then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  await resumoDaTela(pagina);
  // Os avisos do documento ficam em `p.avisos` (escondidos fora da aba Planta): lê o texto, não a tela.
  const aviso = (await pagina.locator('p.avisos').allTextContents()).join(' ');
  confere(/cópia de reserva/.test(aviso), `temporario bom: a abertura avisa a cópia de reserva ("${aviso}")`);
  await esperarRodape(pagina, 'Guardado só aqui');
  const aposPromocaoRecusada = await nomesNoOpfs(pagina);
  const copia = aposPromocaoRecusada.includes('obra.axarq') ? 'obra.axarq' : 'obra.axarq.tmp';
  confere(
    (await hashNoOpfs(pagina, copia)) === hashBom,
    `temporario bom: a promoção recusada deixa a cópia inteira (${aposPromocaoRecusada.join(', ')})`,
  );

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await linhaDe(pagina, 'obra').then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  await resumoDaTela(pagina);
  const nomes = await nomesNoOpfs(pagina);
  confere(
    nomes.includes('obra.axarq') && !nomes.includes('obra.axarq.tmp') && (await hashNoOpfs(pagina, 'obra.axarq')) === hashBom,
    `temporario bom: a abertura seguinte completa a troca (${nomes.join(', ')})`,
  );
}, {});

// 26. Primeira gravação curta (projeto novo, sem definitivo): o aviso sai, o temporário cortado é apagado, e
//     recarregar não mostra projeto fantasma.
await bloco('primeira gravacao curta: sem projeto fantasma', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const bytes = await readFile(EXEMPLO);
  await gravarMensagensDoWorker(pagina);
  await testeDoWorker(pagina, { escritaCurta: 1 });
  await gravarPeloWorker(pagina, 930002, 'novo-curto.axarq', bytes);
  const resposta = await esperarOperacao(pagina, 930002);
  confere(
    resposta?.tipo === 'erro' && /gravou só uma parte/.test(resposta.mensagem),
    `primeira gravação curta: responde o erro de escrita curta (${resposta?.mensagem ?? 'sem resposta'})`,
  );
  confere(
    !(await nomesNoOpfs(pagina)).some((n) => n.startsWith('novo-curto')),
    `primeira gravação curta: nenhum temporário cortado sobra no OPFS (${(await nomesNoOpfs(pagina)).join(', ')})`,
  );
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  const nomesNaLista = await pagina.locator('article.projeto h3').allInnerTexts();
  confere(!nomesNaLista.includes('novo-curto'), `primeira gravação curta: recarregar não mostra projeto fantasma (${nomesNaLista.join(', ') || 'lista vazia'})`);
}, {});

// 27. Promoção: o definitivo que aparece enquanto o temporário espera (atraso de promoção) não é trocado pelo
//     temporário. A promoção confere de novo que o definitivo falta, logo antes do move; se ele existe, pula.
await bloco('promocao: o definitivo que apareceu nao e sobrescrito', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await escreverNoOpfs(pagina, 'promo-y.axarq.tmp', 'temporario antigo');
  await gravarMensagensDoWorker(pagina);
  await testeDoWorker(pagina, { atrasoPromocaoMs: 2000 });
  await mandarAoWorker(pagina, { tipo: 'posse', id: 920010, base: 'promo-y', carregar: true });
  await pagina.waitForTimeout(500);
  await escreverNoOpfs(pagina, 'promo-y.axarq', 'definitivo que apareceu');
  await esperarResposta(pagina, 920010, 'posse');
  await testeDoWorker(pagina, { atrasoPromocaoMs: 0 });
  confere(
    (await hashNoOpfs(pagina, 'promo-y.axarq')) === sha256Texto('definitivo que apareceu'),
    'promocao: o definitivo que apareceu ficou (não foi trocado pelo temporário)',
  );
  confere(
    (await nomesNoOpfs(pagina)).includes('promo-y.axarq.tmp') &&
      (await hashNoOpfs(pagina, 'promo-y.axarq.tmp')) === sha256Texto('temporario antigo'),
    'promocao: o temporário fica como estava (o definitivo já existia)',
  );
}, {});

// 28. Leitura recusada de um temporário bom: a gravação que o encontraria responde o erro da leitura (não o da
//     escrita). O temporário fica como está: não é reescrito (a escrita curta, se rodasse, o cortaria e o apagaria)
//     nem apagado, e o definitivo não aparece.
await bloco('temporario bom: leitura recusada nao reescreve nem apaga', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const bytes = await readFile(EXEMPLO);
  const hashBom = sha256Texto(bytes);
  await escreverBytesNoOpfs(pagina, 'lido.axarq.tmp', bytes);
  await gravarMensagensDoWorker(pagina);

  await testeDoWorker(pagina, { falharLeitura: 1, escritaCurta: 1 });
  await gravarPeloWorker(pagina, 930003, 'lido.axarq', bytes);
  const resposta = await esperarOperacao(pagina, 930003);
  confere(
    resposta?.tipo === 'erro' && /leitura recusada/.test(resposta.mensagem),
    `leitura recusada: a gravação responde o erro da leitura (${resposta?.mensagem ?? 'sem resposta'})`,
  );
  confere(
    (await nomesNoOpfs(pagina)).includes('lido.axarq.tmp') && (await hashNoOpfs(pagina, 'lido.axarq.tmp')) === hashBom,
    `leitura recusada: o temporário bom segue inteiro, sem ser reescrito nem apagado (${(await nomesNoOpfs(pagina)).join(', ')})`,
  );
  confere(!(await nomesNoOpfs(pagina)).includes('lido.axarq'), 'leitura recusada: sem definitivo (a troca não aconteceu)');
}, {});

// 29. Promoção de um diário recusada, com o definitivo faltando: a abertura diz o erro e não cria um diário vazio
//     por cima do temporário. Só o temporário de um diário de 2 passos existe; reabrir promove e oferece os 2 passos.
await bloco('move do diario: promocao recusada nao vira diario vazio', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Passo Um');
  await renomearEEsperar(pagina, 'Passo Dois');
  const diario = 'exemplo-v22.recuperacao';
  confere((await nomesNoOpfs(pagina)).includes(diario), 'promoção do diário: o diário existe com os 2 passos');
  const bytesDoDiario = await bytesNoOpfs(pagina, diario);

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await escreverBytesNoOpfs(pagina, diario + '.tmp', bytesDoDiario);
  await removerDoOpfs(pagina, diario);
  await testeDoWorker(pagina, { falharMove: 1 });
  await abrirPrimeiro(pagina);
  await pagina.waitForFunction(
    () =>
      document.querySelector('p.erro[role="alert"]') ||
      document.querySelector('.resumo') ||
      document.querySelector('section.recuperacao'),
    null,
    { timeout: 30_000 },
  );
  const erroMostrado = await pagina.locator('p.erro[role="alert"]').count();
  confere(erroMostrado > 0, `promoção do diário: a abertura diz o erro (${erroMostrado > 0 ? 'mostrado' : 'abriu sem erro'})`);
  const nomesDepois = await nomesNoOpfs(pagina);
  confere(!nomesDepois.includes(diario), `promoção do diário: não cria diário vazio por cima (${nomesDepois.join(', ')})`);

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 2 alterações não salvas/.test(titulo), `promoção do diário: reabrir oferece os 2 passos (${titulo})`);
}, {});

await navegador.close();
servidor.close();

confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nteste do armazenamento do iPad: tudo certo');
