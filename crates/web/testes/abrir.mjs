// Teste de navegador do PWA (T0-c1): serve o `dist/` do trunk, abre a página num iPad (1180x820),
// envia um `.axarq` com paredes e confere o resumo, a planta, o console e o service worker.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/abrir.mjs
//
// Usa o Chromium do Playwright que já está instalado (não roda `playwright install`). A captura
// vai para CAPTURAS (ou para a pasta dada em AXIORDOS_CAPTURAS).

import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import { extname, join, normalize, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const EXEMPLO = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v22.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/mnt/project-files/webapp-wasm/t0/telas-c1';

const TIPOS = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
};

// Servidor estático mínimo: só arquivos dentro do DIST, com o tipo certo (o `.wasm` precisa de
// `application/wasm` para o navegador compilar em streaming).
function servir() {
  const servidor = createServer(async (pedido, resposta) => {
    try {
      const caminho = normalize(decodeURIComponent(new URL(pedido.url, 'http://x').pathname));
      let arquivo = join(DIST, caminho === '/' ? 'index.html' : caminho);
      if (!arquivo.startsWith(DIST)) throw new Error('fora da pasta');
      if ((await stat(arquivo)).isDirectory()) arquivo = join(arquivo, 'index.html');
      const corpo = await readFile(arquivo);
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

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true });
const contexto = await navegador.newContext({
  viewport: { width: 1180, height: 820 },
  deviceScaleFactor: 2,
  isMobile: false,
});
const pagina = await contexto.newPage();

const erros = [];
pagina.on('pageerror', (erro) => erros.push(`excecao: ${erro.message}`));
pagina.on('console', (msg) => {
  if (msg.type() === 'error') erros.push(`console: ${msg.text()}`);
});

try {
  await pagina.goto(base, { waitUntil: 'load' });
  await pagina.waitForSelector('h1:has-text("Axiordos Arq")', { timeout: 30_000 });
  confere(
    (await pagina.locator('meta[name=viewport]').getAttribute('content'))?.includes('user-scalable=no'),
    'viewport sem zoom da página (user-scalable=no)'
  );

  // Service worker: registrado e ativo (a primeira visita já instala a casca).
  const registro = await pagina.evaluate(async () => {
    const r = await navigator.serviceWorker.ready;
    return { ativo: !!r.active, escopo: r.scope };
  });
  confere(registro.ativo, `service worker registrado e ativo (escopo ${registro.escopo})`);

  // Arquivo que não é .axarq: erro legível, e a tela continua usável.
  await pagina.setInputFiles('input[type=file]', {
    name: 'nao-e.axarq',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from('isto nao e um projeto'),
  });
  await pagina.waitForSelector('.erro', { timeout: 15_000 });
  const textoErro = await pagina.locator('.erro').innerText();
  confere(textoErro.trim().length > 10, `erro legível para arquivo inválido: "${textoErro.trim()}"`);

  // O .axarq de exemplo (3 paredes, 2 níveis, 2 cômodos, 10 móveis).
  await pagina.setInputFiles('input[type=file]', EXEMPLO);
  await pagina.waitForSelector('.resumo', { timeout: 30_000 });
  await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, {
    timeout: 30_000,
  });

  const linhas = await pagina.$$eval('.resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  const resumo = Object.fromEntries(linhas);
  confere(resumo['Versão do formato'] === '22', `versão do formato 22 (veio ${resumo['Versão do formato']})`);
  confere(resumo['Níveis'] === '2', `2 níveis (veio ${resumo['Níveis']})`);
  confere(resumo['Paredes'] === '3', `3 paredes (veio ${resumo['Paredes']})`);
  confere(resumo['Aberturas'] === '3', `3 aberturas (veio ${resumo['Aberturas']})`);
  confere(resumo['Cômodos'] === '2', `2 cômodos (veio ${resumo['Cômodos']})`);
  confere(resumo['Móveis'] === '10', `10 móveis (veio ${resumo['Móveis']})`);
  confere(!!resumo['Projeto'], `nome do projeto mostrado (${resumo['Projeto']})`);

  // A planta: SVG com elementos de desenho (a imagem traz o SVG em data URL).
  const planta = await pagina.evaluate(() => {
    const img = document.querySelector('img.planta-img');
    return { src: img?.getAttribute('src') ?? '', formas: Number(img?.dataset.formas ?? 0) };
  });
  confere(planta.src.startsWith('data:image/svg+xml'), 'planta em SVG (data URL)');
  const svg = decodeURIComponent(planta.src.slice(planta.src.indexOf(',') + 1));
  confere(svg.startsWith('<svg') && /<line /.test(svg), 'SVG da planta tem linhas de parede');
  confere(planta.formas > 20, `planta com formas de desenho (${planta.formas})`);

  // O aviso da planta fica fora dos gestos: a área tem touch-action none.
  const toque = await pagina.$eval('.palco', (el) => getComputedStyle(el).touchAction);
  confere(toque === 'none', `área da planta com touch-action none (veio ${toque})`);

  await pagina.evaluate(() => document.fonts?.ready);
  await pagina.screenshot({ path: join(CAPTURAS, 'abrir-projeto.png'), fullPage: false });
  console.log(`captura: ${join(CAPTURAS, 'abrir-projeto.png')}`);
} catch (erro) {
  falhas.push(`excecao no teste: ${erro.message}`);
  console.log(`FALHA excecao: ${erro.message}`);
  await pagina.screenshot({ path: join(AQUI, '..', '..', '..', 'target', 'falha-web.png') }).catch(() => {});
} finally {
  await navegador.close();
  servidor.close();
}

confere(erros.length === 0, `sem erro no console (${erros.length})`);
for (const e of erros) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  process.exit(1);
}
console.log('\nteste do navegador: tudo certo');
