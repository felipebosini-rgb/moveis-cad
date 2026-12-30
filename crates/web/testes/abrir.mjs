// Teste de navegador do PWA: serve o dist do trunk, abre a página num iPad (1180x820, com toque) e
// confere: a tela, o .axarq de exemplo (resumo e planta), a recusa de arquivo inválido e de arquivo
// grande demais, o console, e o service worker. (A guarda do projeto no iPad, a lista e a
// recuperação ficam em opfs.mjs.) Também confere que o app abre SEM internet depois
// da primeira visita, e que um build novo troca o cache (o cache do build antigo some).
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/abrir.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta da captura;
// padrão /tmp). A pasta do projeto em /mnt/project-files só recebe a captura se ela for dada aqui.
//
// Usa o Chromium do Playwright que já está instalado (não roda `playwright install`).
//
// A vista 3D (T0-c2) precisa de WebGPU: o Chromium daqui o tem por software (SwiftShader), com as
// flags de ARGS_WEBGPU. Sem WebGPU de jeito nenhum (o teste apaga `navigator.gpu`), a tela tem de dizer isso.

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
// A versão do formato sai da fonte (não é um número fixo no teste): `VERSAO_FORMATO` em modelo/src/projeto.rs.
const VERSAO_FORMATO = Number(
  (await readFile(join(AQUI, '..', '..', 'modelo', 'src', 'projeto.rs'), 'utf8')).match(
    /pub const VERSAO_FORMATO: u32 = (\d+);/
  )?.[1] ?? NaN
);
if (!Number.isInteger(VERSAO_FORMATO)) throw new Error('VERSAO_FORMATO não achada em modelo/src/projeto.rs');
const GERADOR_SW = join(AQUI, '..', 'gerar-sw.sh');
const EXEMPLO = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v22.axarq');
// A obra do motor (editor::exemplo::projeto_de_exemplo_com_obra), com e sem móveis: a vista 3D
// confere que os móveis aparecem. Refazer com `cargo test -p editor --test fixture_web -- --ignored`.
const OBRA_COM_MOVEIS = join(AQUI, 'dados', 'obra-com-moveis.axarq');
const OBRA_SEM_MOVEIS = join(AQUI, 'dados', 'obra-sem-moveis.axarq');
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
  return abrirArquivo(pagina, EXEMPLO);
}

// Importa um .axarq (o caminho dado) para o iPad, abre o projeto que acabou de entrar na lista e
// devolve o resumo depois da planta carregar. (T0-c3: escolher o arquivo só guarda o projeto.)
async function abrirArquivo(pagina, caminho) {
  // Com um projeto aberto, volta à lista ("Projetos") antes de importar: a importação aparece lá.
  const voltar = pagina.getByRole('button', { name: 'Projetos', exact: true }).first();
  if (await voltar.isVisible().catch(() => false)) await voltar.click();
  try {
    await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
  } catch (erro) {
    const texto = await pagina.innerText('body').catch(() => '(sem corpo)');
    throw new Error(`a lista de projetos não apareceu; a tela mostra: "${texto.slice(0, 300)}"`);
  }
  // A importação é assíncrona: espera a lista crescer. O projeto recém-importado é o mais novo, então
  // fica na primeira linha (sem isso, o clique pegava o projeto anterior, se a lista ainda não tivesse
  // chegado).
  const antes = await pagina.locator('article.projeto').count();
  await pagina.setInputFiles('input[type=file]', caminho);
  await pagina.waitForFunction(
    (n) => document.querySelectorAll('article.projeto').length >= n + 1,
    antes,
    { timeout: 30_000 },
  );
  // Na tela nova o "Abrir…" fica dentro da lista; o input de arquivo é lido aqui, com a lista na frente.
  confere((await pagina.$eval('input[type=file]', (el) => el.value)) === '', 'input de arquivo limpo depois de importar');
  await pagina.locator('article.projeto').first().getByRole('button', { name: 'Abrir' }).click({ timeout: 30_000 });
  await pagina.waitForSelector('.resumo', { state: 'attached', timeout: 30_000 });
  await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, {
    timeout: 30_000,
  });
  const linhas = await pagina.$$eval('.resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  return Object.fromEntries(linhas);
}

// Testado aqui: com as flags de SwiftShader pelo OpenGL (`--use-angle=swiftshader`), o dispositivo
// do Chromium é perdido logo depois do primeiro quadro (também numa página mínima, sem o programa).
// Com o SwiftShader pelo Vulkan (`--use-angle=vulkan`) o dispositivo se mantém.
const ARGS_WEBGPU = [
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,SkipGpuWatchdog',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--use-angle=vulkan',
];

// Roda antes de qualquer script da página: guarda as memórias do wasm (para medir o tamanho)
// e os dispositivos de GPU pedidos (para o teste perder a placa de propósito).
const GANCHOS_3D = `
  const guardarMemoria = (r) => {
    const memoria = r?.instance?.exports?.memory ?? r?.exports?.memory;
    if (memoria) (window.__memorias ??= []).push(memoria);
    return r;
  };
  const iStream = WebAssembly.instantiateStreaming;
  WebAssembly.instantiateStreaming = async (...a) => guardarMemoria(await iStream(...a));
  const iBytes = WebAssembly.instantiate;
  WebAssembly.instantiate = async (...a) => guardarMemoria(await iBytes(...a));
  if (typeof GPUAdapter !== 'undefined') {
    const pedir = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = function (...a) {
      return pedir.apply(this, a).then((d) => {
        (window.__dispositivos ??= []).push(d);
        // O motivo da perda (destroyed, quando a tela solta a GPU de propósito).
        d.lost.then((info) => {
          d.__motivo = info.reason;
        });
        return d;
      });
    };
  }
`;

// Tamanho e cor da captura do canvas: quantos pixels saíram do fundo, e guarda os pixels com o
// nome dado para comparar depois (`diferenca`).
async function analisarCaptura(pagina, png, nome) {
  return pagina.evaluate(
    async ({ b64, nome }) => {
      const img = new Image();
      img.src = 'data:image/png;base64,' + b64;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = img.width;
      c.height = img.height;
      const x = c.getContext('2d', { willReadFrequently: true });
      x.drawImage(img, 0, 0);
      const d = x.getImageData(0, 0, c.width, c.height).data;
      const fundo = [d[0], d[1], d[2]];
      let fora = 0;
      const cores = new Set();
      for (let i = 0; i < d.length; i += 4) {
        if (Math.abs(d[i] - fundo[0]) + Math.abs(d[i + 1] - fundo[1]) + Math.abs(d[i + 2] - fundo[2]) > 24) fora++;
        cores.add(((d[i] >> 4) << 8) | ((d[i + 1] >> 4) << 4) | (d[i + 2] >> 4));
      }
      (window.__capturas ??= {})[nome] = d;
      return { largura: c.width, altura: c.height, fracaoDoDesenho: fora / (d.length / 4), coresDiferentes: cores.size };
    },
    { b64: png.toString('base64'), nome },
  );
}

// Fração de pixels que mudaram entre duas capturas guardadas por `analisarCaptura`.
async function diferenca(pagina, a, b) {
  return pagina.evaluate(
    ([a, b]) => {
      const A = window.__capturas[a];
      const B = window.__capturas[b];
      let n = 0;
      for (let i = 0; i < A.length; i += 4) {
        if (Math.abs(A[i] - B[i]) + Math.abs(A[i + 1] - B[i + 1]) + Math.abs(A[i + 2] - B[i + 2]) > 30) n++;
      }
      return n / (A.length / 4);
    },
    [a, b],
  );
}

// Espera a vista 3D ficar pronta: o canvas aparece (sem a classe `oculto`) com tamanho.
async function esperarVista3d(pagina) {
  await pagina.waitForFunction(
    () => {
      const c = document.querySelector('canvas.tela3d');
      return !!c && !c.classList.contains('oculto') && c.width > 0;
    },
    null,
    { timeout: 30_000 },
  );
  await esperarQuadro(pagina);
}

// Dá tempo para o quadro agendado (requestAnimationFrame) ser desenhado e apresentado.
async function esperarQuadro(pagina) {
  await pagina.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok()))));
  await new Promise((ok) => setTimeout(ok, 400));
}

// O motivo de perda de cada dispositivo criado nesta página (null enquanto não foi perdido). O
// `lost` resolve logo depois do `destroy`, então espera-se um pouco.
async function motivosDosDispositivos(pagina) {
  const fim = Date.now() + 5_000;
  for (;;) {
    const motivos = await pagina.evaluate(() => (window.__dispositivos ?? []).map((d) => d.__motivo ?? null));
    if (motivos.every((m) => m !== null) || Date.now() > fim) return motivos;
    await new Promise((ok) => setTimeout(ok, 200));
  }
}

// Arrasta com o mouse para baixo até a elevação máxima (a vista de cima). Os móveis ficam atrás das
// paredes de 2,7 m na vista inicial, então a conferência deles é feita daqui.
async function vistaDeCima(pagina) {
  const caixa = await pagina.locator('canvas.tela3d').boundingBox();
  const cx = caixa.x + caixa.width / 2;
  const cy = caixa.y + caixa.height / 2;
  await pagina.mouse.move(cx, cy);
  await pagina.mouse.down();
  await pagina.mouse.move(cx, cy + 240, { steps: 12 });
  await pagina.mouse.up();
  await esperarQuadro(pagina);
}

// Os erros de tela visíveis (a mensagem e o botão de "Tentar de novo" ficam escondidos quando não se aplicam).
async function mensagensVisiveis(pagina) {
  return pagina.$$eval('.erro:not(.oculto)', (els) => els.map((el) => el.textContent?.trim() ?? ''));
}

const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });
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
      textoGrande.includes('Arquivo grande demais para abrir neste aparelho'),
      `arquivo de 300 MiB recusado pelo tamanho: "${textoGrande.trim()}"`
    );
    await rm(pastaGrande, { recursive: true, force: true });

    // O .axarq de exemplo (3 paredes, 2 níveis, 2 cômodos, 10 móveis).
    const resumo = await abrirExemplo(pagina);
    confere(
      resumo['Versão do formato'] === String(VERSAO_FORMATO),
      `versão do formato ${VERSAO_FORMATO}, a de modelo/src/projeto.rs (veio ${resumo['Versão do formato']})`
    );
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

// 4. Vista 3D com WebGPU (por software): desenho, órbita, pinça, Ajustar, perda da placa e o
// "Tentar de novo". A planta continua na aba de planta. A vista é da obra com móveis; a mesma obra
// sem móveis serve de comparação (os móveis têm de aparecer na imagem).
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  await contexto.addInitScript(GANCHOS_3D);
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  try {
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarTela(pagina);
    await abrirArquivo(pagina, OBRA_SEM_MOVEIS);
    await pagina.click('button.aba:has-text("3D")');
    await esperarVista3d(pagina);
    await analisarCaptura(pagina, await pagina.locator('canvas.tela3d').screenshot(), 'so_paredes');
    await vistaDeCima(pagina);
    await analisarCaptura(pagina, await pagina.locator('canvas.tela3d').screenshot(), 'so_paredes_de_cima');
    await pagina.click('button.aba:has-text("Planta")');
    await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 15_000 });

    // A obra com móveis, no mesmo programa (abrir outro projeto leva a aba para a planta).
    const resumo = await abrirArquivo(pagina, OBRA_COM_MOVEIS);
    confere(Number(resumo['Móveis']) > 0, `obra com móveis: o resumo conta móveis (${resumo['Móveis']})`);
    const memoriaAntes = await pagina.evaluate(() => (window.__memorias ?? []).map((m) => m.buffer.byteLength));

    await pagina.click('button.aba:has-text("3D")');
    confere(
      (await pagina.getAttribute('button.aba:has-text("3D")', 'aria-selected')) === 'true',
      'aba 3D marcada depois do clique'
    );
    await esperarVista3d(pagina);
    const memoriaDepois = await pagina.evaluate(() => (window.__memorias ?? []).map((m) => m.buffer.byteLength));
    console.log(`  memória do wasm (bytes): antes da 3D ${memoriaAntes.join(', ')}; depois ${memoriaDepois.join(', ')}`);
    confere((await mensagensVisiveis(pagina)).length === 0, 'nenhuma mensagem de erro com WebGPU disponível');

    // Na aba 3D o resumo e os avisos saem da tela, e o canvas ocupa a altura que sobra (iPad 1180x820).
    confere((await pagina.locator('.resumo:visible').count()) === 0, 'na aba 3D, nenhum .resumo fica visível');
    const tela = pagina.locator('canvas.tela3d');
    const caixaTela = await tela.boundingBox();
    confere(caixaTela.height >= 500, `área 3D com pelo menos 500 px de altura (${Math.round(caixaTela.height)} px)`);

    const tamanho = await pagina.$eval('canvas.tela3d', (c) => [c.width, c.height]);
    confere(
      Math.max(...tamanho) > 0 && Math.max(...tamanho) <= 2048,
      `alvo do desenho ${tamanho[0]}x${tamanho[1]} (lado maior até 2048 px)`
    );
    const cap1 = await tela.screenshot();
    const a1 = await analisarCaptura(pagina, cap1, 'inicio');
    confere(
      a1.fracaoDoDesenho > 0.02 && a1.coresDiferentes > 10,
      `vista 3D desenhada, não vazia nem uniforme (${(a1.fracaoDoDesenho * 100).toFixed(1)}% do quadro fora do fundo, ${a1.coresDiferentes} cores)`
    );
    await writeFile(join(CAPTURAS, 'vista3d.png'), cap1);
    // Vista de cima: a mesma obra com e sem móveis tem de diferir nos pixels dos móveis.
    await vistaDeCima(pagina);
    await analisarCaptura(pagina, await tela.screenshot(), 'de_cima');
    const moveis = await diferenca(pagina, 'so_paredes_de_cima', 'de_cima');
    confere(
      moveis > 0.005,
      `os móveis aparecem na vista de cima: a obra com móveis difere da só com paredes em ${(moveis * 100).toFixed(1)}% dos pixels`
    );
    await writeFile(join(CAPTURAS, 'vista3d-de-cima.png'), await tela.screenshot());
    await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
    await esperarQuadro(pagina);

    // Um dedo (aqui, o mouse) gira a vista: a imagem muda.
    const caixa = await tela.boundingBox();
    const cx = caixa.x + caixa.width / 2;
    const cy = caixa.y + caixa.height / 2;
    await pagina.mouse.move(cx, cy);
    await pagina.mouse.down();
    await pagina.mouse.move(cx + 160, cy + 30, { steps: 12 });
    await pagina.mouse.up();
    await esperarQuadro(pagina);
    const cap2 = await tela.screenshot();
    await analisarCaptura(pagina, cap2, 'orbita');
    const mudouGiro = await diferenca(pagina, 'inicio', 'orbita');
    confere(mudouGiro > 0.02, `um gesto de órbita muda a imagem (${(mudouGiro * 100).toFixed(1)}% dos pixels)`);
    await writeFile(join(CAPTURAS, 'vista3d-orbita.png'), cap2);

    // Dois dedos pinçam (eventos de ponteiro sintéticos, um par de ids): a imagem muda de novo.
    await pagina.evaluate(() => {
      const c = document.querySelector('canvas.tela3d');
      const r = c.getBoundingClientRect();
      const x = r.left + r.width / 2;
      const y = r.top + r.height / 2;
      const ev = (tipo, id, dx) =>
        c.dispatchEvent(new PointerEvent(tipo, { pointerId: id, clientX: x + dx, clientY: y, bubbles: true, pointerType: 'touch', isPrimary: id === 1 }));
      ev('pointerdown', 1, -40);
      ev('pointerdown', 2, 40);
      ev('pointermove', 2, 120);
      ev('pointerup', 1, -40);
      ev('pointerup', 2, 120);
    });
    await esperarQuadro(pagina);
    const cap3 = await tela.screenshot();
    await analisarCaptura(pagina, cap3, 'pinca');
    const mudouPinca = await diferenca(pagina, 'orbita', 'pinca');
    confere(mudouPinca > 0.02, `dois dedos pinçam e a imagem muda (${(mudouPinca * 100).toFixed(1)}% dos pixels)`);

    // "Aproximar" do pé do desenho muda a imagem.
    await pagina.getByRole('button', { name: 'Aproximar', exact: true }).click();
    await esperarQuadro(pagina);
    await analisarCaptura(pagina, await tela.screenshot(), 'aproximar');
    const mudouZoom = await diferenca(pagina, 'pinca', 'aproximar');
    confere(mudouZoom > 0.02, `"Aproximar" muda a imagem (${(mudouZoom * 100).toFixed(1)}% dos pixels)`);

    // "Ajustar" volta à vista do começo (o mesmo desenho, pixel a pixel, quase).
    await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
    await esperarQuadro(pagina);
    const cap4 = await tela.screenshot();
    await analisarCaptura(pagina, cap4, 'ajustar');
    const voltou = await diferenca(pagina, 'inicio', 'ajustar');
    confere(voltou < 0.01, `"Ajustar" volta à vista inicial (${(voltou * 100).toFixed(2)}% dos pixels diferem)`);

    // A placa perde o dispositivo: a tela mostra o erro e o botão; "Tentar de novo" volta a desenhar.
    await pagina.evaluate(() => window.__dispositivos.at(-1).destroy());
    await pagina.waitForFunction(
      () => [...document.querySelectorAll('.erro:not(.oculto)')].some((e) => /perdeu o acesso/.test(e.textContent)),
      null,
      { timeout: 15_000 }
    );
    confere(true, 'perda da placa: mensagem "perdeu o acesso à placa de vídeo" com botão');
    await pagina.click('button:has-text("Tentar de novo")');
    await esperarVista3d(pagina);
    const cap5 = await tela.screenshot();
    const a5 = await analisarCaptura(pagina, cap5, 'retomada');
    confere(a5.fracaoDoDesenho > 0.02, `"Tentar de novo" volta a desenhar (${(a5.fracaoDoDesenho * 100).toFixed(1)}% do quadro)`);
    const voltouRetomada = await diferenca(pagina, 'inicio', 'retomada');
    confere(voltouRetomada < 0.01, `a vista retomada é igual à inicial (${(voltouRetomada * 100).toFixed(2)}% dos pixels diferem)`);

    // Gira a vista e sai para a planta: o dispositivo de cada ida tem de ser destruído (motivo
    // `destroyed`), e a volta à aba 3D mostra a mesma vista de antes de sair.
    await pagina.mouse.move(cx, cy);
    await pagina.mouse.down();
    await pagina.mouse.move(cx - 90, cy, { steps: 8 });
    await pagina.mouse.up();
    await esperarQuadro(pagina);
    await analisarCaptura(pagina, await tela.screenshot(), 'antes_de_sair');
    await pagina.click('button.aba:has-text("Planta")');
    await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 15_000 });
    confere(!(await pagina.$('canvas.tela3d')), 'ao voltar para a planta, a vista 3D sai da página');
    const motivos = await motivosDosDispositivos(pagina);
    confere(
      motivos.length > 0 && motivos.every((m) => m === 'destroyed'),
      `ao sair da aba 3D, cada dispositivo de GPU é destruído (motivos: ${motivos.join(', ')})`
    );
    const planta = await pagina.$eval('img.planta-img', (img) => img.src.startsWith('data:image/svg+xml'));
    confere(planta, 'planta volta a aparecer depois da vista 3D');
    await pagina.click('button.aba:has-text("3D")');
    await esperarVista3d(pagina);
    const cap6 = await tela.screenshot();
    await analisarCaptura(pagina, cap6, 'volta');
    const mantida = await diferenca(pagina, 'antes_de_sair', 'volta');
    confere(mantida < 0.01, `ao voltar à aba 3D, a vista é a de antes de sair (${(mantida * 100).toFixed(2)}% dos pixels diferem)`);
    await pagina.click('button.aba:has-text("Planta")');
    await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 15_000 });
    const memoriaFim = await pagina.evaluate(() => (window.__memorias ?? []).map((m) => m.buffer.byteLength));
    console.log(`  memória do wasm (bytes) no fim: ${memoriaFim.join(', ')}`);
  } catch (erro) {
    falhas.push(`excecao no teste da vista 3D: ${erro.message}`);
    console.log(`FALHA excecao no teste da vista 3D: ${erro.message}`);
    await pagina.screenshot({ path: join(AQUI, '..', '..', '..', 'target', 'falha-web.png') }).catch(() => {});
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

// 5. Sem WebGPU (o navegador não tem `navigator.gpu`): a tela diz o que falta, e a planta segue.
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  await contexto.addInitScript("Object.defineProperty(navigator, 'gpu', { value: undefined, configurable: true });");
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  try {
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarTela(pagina);
    await abrirExemplo(pagina);
    await pagina.click('button.aba:has-text("3D")');
    await pagina.waitForFunction(
      () => [...document.querySelectorAll('.erro:not(.oculto)')].some((e) => /WebGPU/.test(e.textContent)),
      null,
      { timeout: 15_000 }
    );
    const mensagens = await mensagensVisiveis(pagina);
    confere(
      mensagens.some((m) => m.includes('A vista 3D precisa do iPadOS 26, do iOS 26 ou de um navegador com WebGPU.')),
      `sem WebGPU: mensagem na tela ("${mensagens.join(' | ')}")`
    );
    confere(
      await pagina.$eval('canvas.tela3d', (c) => c.classList.contains('oculto')),
      'sem WebGPU: o canvas fica escondido'
    );
    await pagina.click('button.aba:has-text("Planta")');
    await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 15_000 });
    confere(true, 'sem WebGPU: a planta continua funcionando');
  } catch (erro) {
    falhas.push(`excecao no teste sem WebGPU: ${erro.message}`);
    console.log(`FALHA excecao no teste sem WebGPU: ${erro.message}`);
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

// 6. Sem placa (o navegador tem WebGPU, mas o adaptador é nulo): a mesma mensagem, e a planta segue.
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  await contexto.addInitScript('if (navigator.gpu) navigator.gpu.requestAdapter = async () => null;');
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  try {
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarTela(pagina);
    await abrirExemplo(pagina);
    await pagina.click('button.aba:has-text("3D")');
    await pagina.waitForFunction(
      () => [...document.querySelectorAll('.erro:not(.oculto)')].some((e) => /WebGPU/.test(e.textContent)),
      null,
      { timeout: 15_000 }
    );
    const mensagens = await mensagensVisiveis(pagina);
    confere(
      mensagens.some((m) => m.includes('A vista 3D precisa do iPadOS 26, do iOS 26 ou de um navegador com WebGPU.')),
      `adaptador nulo: a mesma mensagem na tela ("${mensagens.join(' | ')}")`
    );
    confere(
      await pagina.$eval('canvas.tela3d', (c) => c.classList.contains('oculto')),
      'adaptador nulo: o canvas fica escondido'
    );
    await pagina.click('button.aba:has-text("Planta")');
    await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 15_000 });
    confere(true, 'adaptador nulo: a planta continua funcionando');
  } catch (erro) {
    falhas.push(`excecao no teste de adaptador nulo: ${erro.message}`);
    console.log(`FALHA excecao no teste de adaptador nulo: ${erro.message}`);
  } finally {
    await contexto.close();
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
