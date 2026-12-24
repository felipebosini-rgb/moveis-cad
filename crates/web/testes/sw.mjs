// Teste da lógica do service worker (M11), sem navegador: roda o sw.js de verdade, com a pré-carga
// que o gerar-sw.sh escreve no build, num ambiente de mentira (caches, Request, fetch). Confere que
// cada item da pré-carga é pedido com cache: 'reload' (o cache do navegador não guarda um
// index.html velho) e que um item que falha derruba a instalação inteira, como antes.
//
// Uso (na raiz do repositório): node crates/web/testes/sw.mjs

import assert from 'node:assert/strict';
import { readFile, writeFile, mkdtemp, rm, mkdir } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { runInNewContext } from 'node:vm';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const SW_FONTE = join(AQUI, '..', 'sw.js');
const GERADOR = join(AQUI, '..', 'gerar-sw.sh');
const BASE = 'https://arq.test/app/sw.js';

// Um Request mínimo: resolve a URL contra o endereço do service worker e guarda o modo de cache.
class Request {
  constructor(entrada, init = {}) {
    this.url = new URL(entrada, BASE).href;
    this.cache = init.cache ?? 'default';
    this.method = init.method ?? 'GET';
    this.mode = init.mode ?? 'same-origin';
  }
}

// Uma resposta de mentira: o texto é o que a rede (ou o cache) devolveu.
function resposta(texto) {
  return { ok: true, texto, clone: () => resposta(texto) };
}

// O endereço sem a busca (`?v=...`), como o `ignoreSearch` do cache compara.
function semBusca(url) {
  const pura = new URL(url);
  pura.search = '';
  return pura.href;
}

// Roda o `codigo` do sw.js num ambiente de mentira. `falhar` lista os fins de URL que a rede recusa.
// `guardadosIniciais`: [url, texto] já no cache da versão. `rede`: função (url) -> texto da rede; sem ela,
// a rede está fora (cada pedido falha, como sem internet).
function rodarServiceWorker(codigo, { falhar = [], guardadosIniciais = [], rede = null } = {}) {
  const pedidos = [];
  const pedidosDeRede = [];
  const guardados = new Map(guardadosIniciais.map(([url, texto]) => [url, resposta(texto)]));
  const cache = {
    addAll: async (lista) => {
      await Promise.all(
        lista.map(async (item) => {
          pedidos.push(item);
          const url = typeof item === 'string' ? item : item.url;
          if (falhar.some((fim) => url.endsWith(fim))) {
            throw new TypeError(`falha de rede em ${url}`);
          }
        }),
      );
    },
    match: async (pedido, opcoes = {}) => {
      if (guardados.has(pedido.url)) return guardados.get(pedido.url);
      if (opcoes.ignoreSearch) {
        for (const [url, valor] of guardados) {
          if (semBusca(url) === semBusca(pedido.url)) return valor;
        }
      }
      return undefined;
    },
    put: async (pedido, valor) => {
      guardados.set(pedido.url, valor);
    },
  };
  const ouvintes = {};
  let pulouEspera = false;
  const self = {
    location: new URL(BASE),
    addEventListener: (tipo, funcao) => {
      ouvintes[tipo] = funcao;
    },
    skipWaiting: async () => {
      pulouEspera = true;
    },
    clients: { claim: async () => {} },
  };
  const contexto = {
    self,
    Request,
    URL,
    caches: {
      open: async () => cache,
      keys: async () => [],
      delete: async () => true,
    },
    fetch: async (pedido) => {
      pedidosDeRede.push(pedido.url);
      if (!rede) throw new TypeError('sem rede neste teste');
      return resposta(rede(pedido.url));
    },
    console,
  };
  runInNewContext(codigo, contexto);
  return {
    pedidos,
    pedidosDeRede,
    guardados,
    // Dispara o evento fetch de um pedido e devolve a resposta (ou o erro) que o sw.js entregou.
    buscar: async (url) => {
      let entregue;
      ouvintes.fetch({
        request: new Request(url),
        respondWith: (promessa) => {
          entregue = promessa;
        },
      });
      return entregue;
    },
    pulouEspera: () => pulouEspera,
    instalar: async () => {
      let espera;
      ouvintes.install({
        waitUntil: (promessa) => {
          espera = promessa;
        },
      });
      await espera;
    },
  };
}

// O build de teste: três arquivos, e o gerador do trunk escrevendo a pré-carga no sw.js.
async function buildComGerador() {
  const pasta = await mkdtemp(join(tmpdir(), 'axiordos-sw-'));
  await writeFile(join(pasta, 'index.html'), '<!doctype html>');
  await writeFile(join(pasta, 'app.js'), 'console.log(1);');
  await mkdir(join(pasta, 'pacote'));
  await writeFile(join(pasta, 'pacote', 'app_bg.wasm'), 'bytes');
  await writeFile(join(pasta, 'sw.js'), await readFile(SW_FONTE, 'utf8'));
  execFileSync('sh', [GERADOR, pasta], { stdio: 'pipe' });
  return pasta;
}

const pasta = await buildComGerador();
try {
  const gerado = await readFile(join(pasta, 'sw.js'), 'utf8');
  const esperados = ['app.js', 'index.html', 'pacote/app_bg.wasm'].map(
    (f) => new URL(f, BASE).href,
  );

  // 1. Cada item da pré-carga vai como Request com cache: 'reload'.
  {
    const sw = rodarServiceWorker(gerado);
    await sw.instalar();
    assert.equal(sw.pedidos.length, esperados.length, JSON.stringify(sw.pedidos));
    for (const pedido of sw.pedidos) {
      assert.ok(pedido instanceof Request, `item sem Request: ${JSON.stringify(pedido)}`);
      assert.equal(pedido.cache, 'reload', pedido.url);
    }
    assert.deepEqual(sw.pedidos.map((p) => p.url).sort(), [...esperados].sort());
    assert.equal(sw.pulouEspera(), true, 'a instalação tem de assumir (skipWaiting)');
    console.log('ok: itens da pré-carga pedidos com cache: reload');
  }

  // 2. Um item que falha derruba a instalação inteira, como antes (sem skipWaiting).
  {
    const sw = rodarServiceWorker(gerado, { falhar: ['pacote/app_bg.wasm'] });
    await assert.rejects(sw.instalar(), /falha de rede/);
    assert.equal(sw.pulouEspera(), false, 'instalação falha: não pode assumir');
    console.log('ok: um item que falha derruba a instalação inteira');
  }

  // 3. O worker com `?v=` (hash do conteúdo) e o cache primeiro. O worker velho, sem `?v=`, está no cache.
  const velho = [new URL('opfs-worker.js', BASE).href, 'VELHO'];
  const comVersao = 'opfs-worker.js?v=x';
  {
    const sw = rodarServiceWorker(gerado, { guardadosIniciais: [velho], rede: () => 'NOVO' });
    const recebida = await sw.buscar(comVersao);
    assert.equal(recebida.texto, 'NOVO', 'com rede: responde o da rede, não o do cache sem ?v=');
    assert.deepEqual(sw.pedidosDeRede, [new URL(comVersao, BASE).href]);
    assert.equal(sw.guardados.get(new URL(comVersao, BASE).href).texto, 'NOVO', 'a rede guarda a resposta');
    console.log('ok: com rede, opfs-worker.js?v=x vem da rede');
  }
  {
    const sw = rodarServiceWorker(gerado, { guardadosIniciais: [velho] });
    const recebida = await sw.buscar(comVersao);
    assert.equal(recebida.texto, 'VELHO', 'sem rede: responde o que está no cache');
    console.log('ok: sem rede, opfs-worker.js?v=x responde o do cache');
  }
  {
    const sw = rodarServiceWorker(gerado);
    await assert.rejects(sw.buscar(comVersao), /sem rede neste teste/, 'sem rede e sem nada no cache: erro');
    console.log('ok: sem rede e sem nada no cache, erro');
  }
  {
    const sw = rodarServiceWorker(gerado, { guardadosIniciais: [velho], rede: () => 'NOVO' });
    const exato = new URL(comVersao, BASE).href;
    sw.guardados.set(exato, resposta('EXATO'));
    const recebida = await sw.buscar(comVersao);
    assert.equal(recebida.texto, 'EXATO', 'com a URL exata no cache: responde dela, sem rede');
    assert.deepEqual(sw.pedidosDeRede, [], 'a rede não é pedida quando a URL exata está no cache');
    console.log('ok: URL exata no cache responde sem rede');
  }
} finally {
  await rm(pasta, { recursive: true, force: true });
}
