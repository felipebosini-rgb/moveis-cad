// Teste de navegador do PWA: serve o dist do trunk, abre a página num iPad (1180x820, com toque) e
// confere: a tela, o .axarq de exemplo (resumo e planta), a recusa de arquivo inválido e de arquivo
// grande demais, o console, e o service worker. Também confere que o app abre SEM internet depois
// da primeira visita, e que um build novo troca o cache (o cache do build antigo some).
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/abrir.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta da captura;
// padrão /tmp). A pasta do projeto em /mnt/project-files só recebe a captura se ela for dada aqui.
//
// Usa o Chromium do Playwright que já está instalado (não roda `playwright install`).

import { createServer } from 'node:http';
import { readFile, stat, cp, writeFile, mkdtemp, rm, truncate } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { extname, join, normalize, dirname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const GERADOR_SW = join(AQUI, '..', 'gerar-sw.sh');
const EXEMPLO = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v22.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';

// iPad em paisagem: a tela, o toque e a escala do aparelho.
const OPCOES_IPAD = {
  viewport: { width: 1180, height: 820 },
  deviceScaleFactor: 2,
  isMobile: true,
  hasTouch: true,
};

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

// Pasta servida agora. Muda no meio do teste para simular o deploy de um build novo.
let raiz = DIST;

// Servidor estático mínimo: só arquivos dentro da pasta servida, com o tipo certo (o `.wasm`
// precisa de `application/wasm` para o navegador compilar em streaming).
function servir() {
  const servidor = createServer(async (pedido, resposta) => {
    try {
      const caminho = normalize(decodeURIComponent(new URL(pedido.url, 'http://x').pathname));
      let arquivo = join(raiz, caminho === '/' ? 'index.html' : caminho);
      if (arquivo !== raiz && !arquivo.startsWith(raiz + sep)) throw new Error('fora da pasta');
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

// Um build novo de mentira, mas com o mesmo gancho do trunk: copia o dist, muda o index.html
// (um comentário no head) e roda o gerador sobre a cópia. Assim a versão do cache muda, como
// mudaria num build de verdade.
async function gerarBuildNovo() {
  const pasta = await mkdtemp(join(tmpdir(), 'axiordos-build-novo-'));
  await cp(DIST, pasta, { recursive: true });
  const indice = join(pasta, 'index.html');
  const texto = await readFile(indice, 'utf8');
  await writeFile(indice, texto.replace('</head>', '<!-- build de teste 2 --></head>'));
  execFileSync('sh', [GERADOR_SW, pasta], { stdio: 'pipe' });
  return pasta;
}

const falhas = [];
function confere(condicao, descricao) {
  console.log(`${condicao ? 'ok   ' : 'FALHA'} ${descricao}`);
  if (!condicao) falhas.push(descricao);
}

// Liga os erros da página (exceção e console de erro) numa lista.
function ligarErros(pagina, erros) {
  pagina.on('pageerror', (erro) => erros.push(`excecao: ${erro.message}`));
  pagina.on('console', (msg) => {
    if (msg.type() === 'error') erros.push(`console: ${msg.text()}`);
  });
}

// Espera o wasm montar a tela (o h1 só existe depois do Leptos).
async function esperarTela(pagina) {
  await pagina.waitForSelector('h1:has-text("Axiordos Arq")', { timeout: 30_000 });
}

// Espera o service worker controlar a página. Com clients.claim isso vale já na primeira visita.
async function esperarControle(pagina) {
  await pagina.waitForFunction(() => !!navigator.serviceWorker.controller, null, { timeout: 30_000 });
}

// Espera o cache da versão nova ficar sozinho (o antigo saiu). Faz a espera em Node, não com
// waitForFunction: o Playwright não espera uma Promise devolvida pela função da página.
async function esperarCacheNovo(pagina, velho, limiteMs = 60_000) {
  const fim = Date.now() + limiteMs;
  for (;;) {
    const nomes = await pagina.evaluate(() => caches.keys());
    if ((nomes.length === 1 && nomes[0] !== velho) || Date.now() > fim) return nomes;
    await new Promise((ok) => setTimeout(ok, 500));
  }
}

// Envia o .axarq de exemplo e devolve o resumo (rótulo -> valor) depois da planta carregar.
async function abrirExemplo(pagina) {
  await pagina.setInputFiles('input[type=file]', EXEMPLO);
  await pagina.waitForSelector('.resumo', { timeout: 30_000 });
  await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, {
    timeout: 30_000,
  });
  const linhas = await pagina.$$eval('.resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  return Object.fromEntries(linhas);
}

const navegador = await chromium.launch({ headless: true });
const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const errosGerais = [];

// 1. Fluxo principal, online, no iPad.
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  try {
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarTela(pagina);
    confere(
      (await pagina.locator('meta[name=viewport]').getAttribute('content'))?.includes('user-scalable=no'),
      'viewport sem zoom da página (user-scalable=no)'
    );
    confere(
      (await pagina.$eval('body', (el) => getComputedStyle(el).touchAction)) === 'manipulation',
      'corpo com touch-action manipulation (sem zoom de toque duplo)'
    );

    // Service worker: registrado, ativo e controlando a página.
    const registro = await pagina.evaluate(async () => {
      const r = await navigator.serviceWorker.ready;
      return { ativo: !!r.active, escopo: r.scope };
    });
    confere(registro.ativo, `service worker registrado e ativo (escopo ${registro.escopo})`);
    await esperarControle(pagina);
    confere(true, 'service worker controla a página já na primeira visita');

    // Arquivo que não é .axarq: erro legível, e a tela continua usável.
    await pagina.setInputFiles('input[type=file]', {
      name: 'nao-e.axarq',
      mimeType: 'application/octet-stream',
      buffer: Buffer.from('isto nao e um projeto'),
    });
    await pagina.waitForSelector('.erro', { timeout: 15_000 });
    const textoErro = await pagina.locator('.erro').innerText();
    confere(textoErro.trim().length > 10, `erro legível para arquivo inválido: "${textoErro.trim()}"`);

    // Arquivo grande demais: um arquivo esparso de 300 MiB (acima do limite do iPad, de 286 MiB).
    // Não ocupa disco, e a tela tem de recusar pelo tamanho, sem ler o conteúdo.
    const pastaGrande = await mkdtemp(join(tmpdir(), 'axiordos-grande-'));
    const grande = join(pastaGrande, 'grande.axarq');
    await writeFile(grande, '');
    await truncate(grande, 300 * 1024 * 1024);
    await pagina.setInputFiles('input[type=file]', grande);
    await pagina.waitForFunction(() => /grande demais/.test(document.querySelector('.erro')?.textContent ?? ''), null, {
      timeout: 15_000,
    });
    const textoGrande = await pagina.locator('.erro').innerText();
    confere(
      textoGrande.includes('Arquivo grande demais para abrir no iPad'),
      `arquivo de 300 MiB recusado pelo tamanho: "${textoGrande.trim()}"`
    );
    await rm(pastaGrande, { recursive: true, force: true });

    // O .axarq de exemplo (3 paredes, 2 níveis, 2 cômodos, 10 móveis).
    const resumo = await abrirExemplo(pagina);
    confere(resumo['Versão do formato'] === '22', `versão do formato 22 (veio ${resumo['Versão do formato']})`);
    confere(resumo['Níveis'] === '2', `2 níveis (veio ${resumo['Níveis']})`);
    confere(resumo['Paredes'] === '3', `3 paredes (veio ${resumo['Paredes']})`);
    confere(resumo['Aberturas'] === '3', `3 aberturas (veio ${resumo['Aberturas']})`);
    confere(resumo['Cômodos'] === '2', `2 cômodos (veio ${resumo['Cômodos']})`);
    confere(resumo['Móveis'] === '10', `10 móveis (veio ${resumo['Móveis']})`);
    confere(!!resumo['Projeto'], `nome do projeto mostrado (${resumo['Projeto']})`);

    // A planta: SVG com elementos de desenho, e o nome do nível que ela mostra.
    const planta = await pagina.evaluate(() => {
      const img = document.querySelector('img.planta-img');
      return { src: img?.getAttribute('src') ?? '', formas: Number(img?.dataset.formas ?? 0) };
    });
    confere(planta.src.startsWith('data:image/svg+xml'), 'planta em SVG (data URL)');
    const svg = decodeURIComponent(planta.src.slice(planta.src.indexOf(',') + 1));
    confere(svg.startsWith('<svg') && /<line /.test(svg), 'SVG da planta tem linhas de parede');
    confere(planta.formas > 20, `planta com formas de desenho (${planta.formas})`);
    const rotuloPlanta = await pagina.$eval('.planta-nivel', (el) => el.textContent?.trim() ?? '');
    confere(rotuloPlanta.startsWith('Planta: '), `tela mostra qual nível é a planta ("${rotuloPlanta}")`);

    // O input foi limpo depois de abrir: o mesmo arquivo pode ser escolhido de novo.
    const valorDoInput = await pagina.$eval('input[type=file]', (el) => el.value);
    confere(valorDoInput === '', 'input de arquivo limpo depois de abrir');

    // A área da planta é a única com touch-action none (a página não rola nem dá zoom ali).
    const toque = await pagina.$eval('.palco', (el) => getComputedStyle(el).touchAction);
    confere(toque === 'none', `área da planta com touch-action none (veio ${toque})`);

    await pagina.evaluate(() => document.fonts?.ready);
    const captura = join(CAPTURAS, 'abrir-projeto.png');
    await pagina.screenshot({ path: captura, fullPage: false });
    console.log(`captura: ${captura}`);
  } catch (erro) {
    falhas.push(`excecao no teste: ${erro.message}`);
    console.log(`FALHA excecao: ${erro.message}`);
    await pagina.screenshot({ path: join(AQUI, '..', '..', '..', 'target', 'falha-web.png') }).catch(() => {});
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

// 2. Primeira visita, depois sem internet: a casca monta e abre um .axarq.
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  try {
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarTela(pagina);
    await esperarControle(pagina);
    await contexto.setOffline(true);
    await pagina.reload({ waitUntil: 'load' });
    await esperarTela(pagina);
    confere(true, 'sem internet depois da primeira visita: a tela monta (wasm e js do cache)');

    const resumo = await abrirExemplo(pagina);
    confere(resumo['Paredes'] === '3', `sem internet: abre o .axarq e mostra o resumo (paredes ${resumo['Paredes']})`);

    // Qualquer navegação do escopo cai na mesma casca: o endereço da raiz e o index.html.
    await pagina.goto(`${base}index.html`, { waitUntil: 'load' });
    await esperarTela(pagina);
    confere(true, 'sem internet: /index.html também abre a casca');
    await contexto.setOffline(false);
  } catch (erro) {
    falhas.push(`excecao no teste offline: ${erro.message}`);
    console.log(`FALHA excecao no teste offline: ${erro.message}`);
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

// 3. Build novo: o cache do build antigo some, e o novo passa a servir (também sem internet).
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  let pastaNova = null;
  try {
    raiz = DIST;
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarTela(pagina);
    await esperarControle(pagina);
    const antes = await pagina.evaluate(() => caches.keys());
    confere(antes.length === 1, `um cache só no build 1 (${antes.join(', ')})`);

    pastaNova = await gerarBuildNovo();
    raiz = pastaNova;
    await pagina.reload({ waitUntil: 'load' });
    const depois = await esperarCacheNovo(pagina, antes[0]);
    confere(
      depois.length === 1 && depois[0] !== antes[0],
      `build novo troca o cache: ${antes[0]} saiu, ${depois.join(' ')} ficou`
    );

    await contexto.setOffline(true);
    await pagina.reload({ waitUntil: 'load' });
    await esperarTela(pagina);
    const versao2 = await pagina.evaluate(() => document.documentElement.outerHTML.includes('build de teste 2'));
    confere(versao2, 'sem internet, a raiz abre a versão nova (index.html do mesmo cache)');
    await contexto.setOffline(false);
  } catch (erro) {
    falhas.push(`excecao no teste de build novo: ${erro.message}`);
    console.log(`FALHA excecao no teste de build novo: ${erro.message}`);
  } finally {
    raiz = DIST;
    await contexto.close();
    if (pastaNova) await rm(pastaNova, { recursive: true, force: true });
  }
  errosGerais.push(...erros);
}

await navegador.close();
servidor.close();

confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  process.exit(1);
}
console.log('\nteste do navegador: tudo certo');
