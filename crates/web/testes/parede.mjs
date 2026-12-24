// Teste de navegador da parede vista de frente (P2a, "Detalhar parede") no iPad: a vista abre pelo painel da
// parede, mostra as cotas, o espelho dos dois lados, a volta à planta, o desfazer com limite, a largura estimada,
// os gestos, o layout nas duas orientações e um projeto do desktop com móveis.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque, escala 1) e confere:
//   1. a parede tocada por dentro abre o painel "Vista de dentro: ..."; "Detalhar parede" abre a vista; a corrente
//      de cotas soma a largura (±1), há pé-direito e altura de abertura, e só a janela tem peitoril;
//   2. espelho: o primeiro trecho de um lado é o último do outro (±1), e os dois lados são diferentes;
//   3. "Voltar para a planta" devolve a câmera da planta como estava; trocar de aba com a vista aberta a mantém;
//      (a) ampliada, trocar de aba e voltar: a câmera é a mesma; (b) "Ajustar", trocar de aba e voltar: a câmera
//      é a do enquadramento; (c) numa sala com divisória, "Ver do outro lado" mostra de novo o aviso de largura;
//   4. "Desfazer" na vista, sem mudança feita depois de abrir, mostra o limite e não muda a planta;
//   5. largura estimada: aviso e cota cinza; depois de travar a medida na planta, cota cheia e sem aviso;
//   6. um dedo arrasta, a pinça amplia, a caneta não cria nada, "Ajustar" volta ao enquadramento;
//   7. nas duas orientações (1180x820 e 820x1180): nada da parede debaixo da miniatura, textos de cota dentro
//      da folha, sem rolagem lateral;
//   8. obra com móveis (sem nível): uma parede com abertura abre a vista com título, cotas e formas (data-formas > 0);
//   9. parede que saiu do desenho (dividida, depois desfeita): volta à planta com o aviso;
//  10. desfazer dentro da vista: refazer, desfazer e o limite, com e sem "Ver do outro lado";
//  11. (o mesmo de 10, numa sala com divisória, com "Ver do outro lado" no meio);
//  12. a câmera ampliada sobrevive a "Salvar", e o aviso da abertura não repete;
//  13. parede solta: título "Parede solta", cota com "eixo" e o aviso do eixo;
//  14. nenhum erro no console.
// Capturas em cada um dos blocos 1, 2, 7, 8 e 13 (AXIORDOS_CAPTURAS). O bloco 7 tem porta a 97 mm do canto e janela.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/parede.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta das capturas; padrão /tmp).

import { createServer } from 'node:http';
import { readFile, stat, mkdtemp } from 'node:fs/promises';
import { extname, join, normalize, dirname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { inflateRawSync } from 'node:zlib';
import { isDeepStrictEqual } from 'node:util';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const OBRA = join(AQUI, 'dados', 'obra-com-moveis.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';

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

// As flags do WebGPU por software (as mesmas de `croqui.mjs`): a aba 3D da página precisa delas para carregar.
const ARGS_WEBGPU = [
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,SkipGpuWatchdog',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--use-angle=vulkan',
];

const OPCOES_IPAD = {
  viewport: { width: 1180, height: 820 },
  deviceScaleFactor: 1,
  isMobile: true,
  hasTouch: true,
  acceptDownloads: true,
};

// A armação do `croqui.mjs` (servidor, `bloco`, `confere`, erros do console): copiada por nome, sem alterar nada.
const errosGerais = [];

const falhas = [];

function confere(condicao, descricao) {
  console.log(`${condicao ? 'ok   ' : 'FALHA'} ${descricao}`);
  if (!condicao) falhas.push(descricao);
}

const GANCHO = `
  const Original = window.Worker;
  window.Worker = function (...args) {
    const worker = new Original(...args);
    (window.__workers ??= []).push(worker);
    return worker;
  };
`;

function servir() {
  const servidor = createServer(async (pedido, resposta) => {
    try {
      const caminho = normalize(decodeURIComponent(new URL(pedido.url, 'http://x').pathname));
      let arquivo = join(DIST, caminho === '/' ? 'index.html' : caminho);
      if (arquivo !== DIST && !arquivo.startsWith(DIST + sep)) throw new Error('fora da pasta');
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

function ligarErros(pagina, erros) {
  pagina.on('pageerror', (erro) => erros.push(`excecao: ${erro.message}`));
  pagina.on('console', (msg) => {
    if (msg.type() === 'error') erros.push(`console: ${msg.text()}`);
  });
}

async function novoContexto(navegador) {
  const contexto = await navegador.newContext(OPCOES_IPAD);
  await contexto.addInitScript(GANCHO);
  return contexto;
}

function arquivo(nome, bytes) {
  return { name: nome, mimeType: 'application/octet-stream', buffer: bytes };
}

async function esperarLista(pagina) {
  await pagina.waitForSelector('h2:has-text("Projetos neste iPad")', { timeout: 30_000 });
}

async function esperarTexto(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction((t) => document.body.innerText.includes(t), texto, { timeout: limiteMs });
}

async function capturar(pagina, nome) {
  await pagina.screenshot({ path: join(CAPTURAS, nome) }).catch((erro) => confere(false, `captura ${nome} falhou: ${erro.message}`));
}

async function clicarAba(pagina, nome) {
  await pagina.locator('nav.abas').getByRole('tab', { name: nome, exact: true }).click();
}

async function abaEscolhida(pagina) {
  return pagina.locator('nav.abas [role=tab][aria-selected=true]').innerText().catch(() => '');
}

const transformacaoDaCamera = (pagina) => pagina.evaluate(() => document.querySelector('g.camera').getAttribute('transform'));

async function camera(pagina) {
  return pagina.evaluate(() => {
    const svg = document.querySelector('svg.folha');
    const r = svg.getBoundingClientRect();
    const [a, , , d, e, f] = svg
      .querySelector('g.camera')
      .getAttribute('transform')
      .replace(/matrix\(|\)/g, '')
      .trim()
      .split(/\s+/)
      .map(Number);
    return { a, d, e, f, esquerda: r.left + svg.clientLeft, topo: r.top + svg.clientTop, altura: r.height, largura: r.width };
  });
}

function naTela(cam, x, y) {
  return [cam.esquerda + cam.a * x + cam.e, cam.topo + cam.d * -y + cam.f];
}

async function tracar(pagina, pontosMm, { tipo = 'pen', id = 1 } = {}) {
  const cam = await camera(pagina);
  let semente = 7 + id;
  const tremor = () => {
    semente = (semente * 1103515245 + 12345) % 2147483648;
    return ((semente / 2147483648) * 3 - 1.5);
  };
  const pontos = [];
  for (let i = 0; i < pontosMm.length - 1; i++) {
    const [x0, y0] = pontosMm[i];
    const [x1, y1] = pontosMm[i + 1];
    for (let k = 0; k < 6; k++) {
      const t = k / 6;
      const [px, py] = naTela(cam, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
      pontos.push([px + tremor(), py + tremor()]);
    }
  }
  const [ux, uy] = naTela(cam, pontosMm.at(-1)[0], pontosMm.at(-1)[1]);
  pontos.push([ux, uy]);
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x: pontos[0][0], y: pontos[0][1] },
    ...pontos.slice(1).map(([x, y]) => ({ t: 'pointermove', id, tipo, x, y })),
    { t: 'pointerup', id, tipo, x: pontos.at(-1)[0], y: pontos.at(-1)[1] },
  ]);
}

async function enviar(pagina, eventos) {
  await pagina.evaluate((lista) => {
    const svg = document.querySelector('svg.folha');
    for (const e of lista) {
      svg.dispatchEvent(
        new PointerEvent(e.t, {
          pointerId: e.id,
          pointerType: e.tipo,
          isPrimary: e.id === 1,
          clientX: e.x,
          clientY: e.y,
          button: 0,
          buttons: e.t === 'pointerup' || e.t === 'pointercancel' ? 0 : 1,
          bubbles: true,
          cancelable: true,
        }),
      );
    }
  }, eventos);
}

function arrastePx(id, tipo, de, ate, passos = 4) {
  const eventos = [{ t: 'pointerdown', id, tipo, x: de[0], y: de[1] }];
  for (let i = 1; i <= passos; i++) {
    const t = i / passos;
    eventos.push({ t: 'pointermove', id, tipo, x: de[0] + (ate[0] - de[0]) * t, y: de[1] + (ate[1] - de[1]) * t });
  }
  return eventos;
}

const RETANGULO = [
  [-2000, -1500],
  [2000, -1500],
  [2000, 1500],
  [-2000, 1500],
  [-2000, -1500],
];

const DIVISORIA = [
  [0, -1500],
  [0, 1500],
];

async function ajustar(pagina) {
  await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
}

const PASTA_TEMP = await mkdtemp(join(tmpdir(), 'croqui-'));

function lerZip(bytes) {
  const fim = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  if (fim < 0) throw new Error('zip sem diretório central');
  const quantas = bytes.readUInt16LE(fim + 10);
  let p = bytes.readUInt32LE(fim + 16);
  const entradas = {};
  for (let i = 0; i < quantas; i++) {
    if (bytes.readUInt32LE(p) !== 0x02014b50) throw new Error('diretório central inválido');
    const metodo = bytes.readUInt16LE(p + 10);
    const comprimido = bytes.readUInt32LE(p + 20);
    const nomeLen = bytes.readUInt16LE(p + 28);
    const extraLen = bytes.readUInt16LE(p + 30);
    const comentLen = bytes.readUInt16LE(p + 32);
    const local = bytes.readUInt32LE(p + 42);
    const nome = bytes.toString('utf8', p + 46, p + 46 + nomeLen);
    const inicio = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28);
    const dados = bytes.subarray(inicio, inicio + comprimido);
    entradas[nome] = metodo === 0 ? Buffer.from(dados) : inflateRawSync(dados);
    p += 46 + nomeLen + extraLen + comentLen;
  }
  return entradas;
}

async function exportarProjeto(pagina) {
  const atual = await abaEscolhida(pagina);
  await clicarAba(pagina, 'Planta');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  const caminho = join(PASTA_TEMP, `exp-${Date.now()}-${Math.random().toString(36).slice(2)}.axarq`);
  await download.saveAs(caminho);
  if (atual) await clicarAba(pagina, atual);
  return JSON.parse(lerZip(await readFile(caminho))['projeto.json'].toString('utf8'));
}

async function avisoDaFolha(pagina) {
  const faixa = pagina.locator('.faixa-folha');
  return (await faixa.count()) > 0 ? faixa.first().innerText() : null;
}

async function novoProjeto(pagina, nome) {
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  if (nome) await pagina.locator('section.novo-projeto input.campo').fill(nome);
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
}

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarLista(pagina);
  return pagina;
}

async function bloco(nome, corpo) {
  const contexto = await novoContexto(navegador);
  const erros = [];
  try {
    await corpo(contexto, erros);
  } catch (erro) {
    falhas.push(`excecao em "${nome}": ${erro.message}`);
    console.log(`FALHA excecao em "${nome}": ${erro.message}`);
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

async function tocarPx(pagina, x, y, tipo = 'touch', id = 1) {
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x, y },
    { t: 'pointerup', id, tipo, x, y },
  ]);
}

async function tocarMm(pagina, x, y, tipo = 'touch') {
  const cam = await camera(pagina);
  const [px, py] = naTela(cam, x, y);
  await tocarPx(pagina, px, py, tipo);
}

async function digitarNoTeclado(pagina, texto) {
  const teclado = pagina.getByRole('group', { name: 'Teclado da medida' });
  for (const c of texto) {
    await teclado.getByRole('button', { name: c === '.' ? ',' : c, exact: true }).click();
  }
}

function ferramenta(pagina, nome) {
  return pagina.getByRole('radio', { name: nome, exact: true });
}

async function salaComDivisoria(pagina, { divisoria = true } = {}) {
  await tracar(pagina, RETANGULO);
  if (divisoria) await tracar(pagina, DIVISORIA, { id: 2 });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
}

// A faixa da folha ou da vista (informação e falha), como texto.
const textoDaFaixa = (pagina) => pagina.locator('.faixas-folha').innerText().catch(() => '');

// Quantas paredes o projeto tem agora (o export lê o projeto; a vista é refeita ao voltar da aba).
const contarParedes = async (pagina) => Object.keys((await exportarProjeto(pagina)).paredes).length;

// Um botão da barra da vista, pelo começo do nome ("Desfazer", "Refazer", "Salvar").
const botaoDaVista = (pagina, nome) => pagina.locator('section.vista-parede').getByRole('button', { name: nome });

// Parede solta, longe da sala (x de 5000 a 6500 mm, sem cômodo em volta).
const SOLTA = [
  [5000, 0],
  [6500, 0],
];
// A mensagem do limite do "Desfazer" da vista.
const MSG_LIMITE = 'Nada mais para desfazer nesta parede. O resto se desfaz na planta.';
// O aviso da largura estimada (a faixa da vista).
const AVISO_ESTIMADA = 'A largura desta parede ainda é estimada. Confira na planta.';

// Dois toques de dedo que se afastam sobre a vista: a pinça amplia.
async function pincaNaVista(pagina) {
  const caixa = await pagina.locator('svg.vista-da-parede').boundingBox();
  const cx = caixa.x + caixa.width / 2;
  const cy = caixa.y + caixa.height / 2;
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: cx - 40, y: cy },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: cx + 40, y: cy },
    { t: 'pointermove', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointermove', id: 2, tipo: 'touch', x: cx + 120, y: cy },
    { t: 'pointerup', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointerup', id: 2, tipo: 'touch', x: cx + 120, y: cy },
  ]);
}

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });

// As cotas da vista, na ordem da lista, com o que o teste confere: o que medem, o valor, se é palpite (cinza) e
// onde a linha está (para ordenar a corrente da esquerda para a direita).
async function cotasDaVista(pagina) {
  return pagina.$$eval('section.vista-parede g.cotas g.cota', (els) =>
    els.map((e) => {
      const texto = e.querySelector('text.cota-valor')?.textContent ?? '';
      const linha = e.querySelector('line.cota-linha').getBoundingClientRect();
      return {
        qual: e.getAttribute('data-cota'),
        texto,
        valor: Number(texto.replace(',', '.').replace(/[^0-9.-]/g, '')),
        estimada: (e.getAttribute('class') ?? '').includes('cota-estimada'),
        x: linha.left,
      };
    }),
  );
}

// Os trechos e as aberturas da corrente (faixa de baixo), da esquerda para a direita.
const correnteDe = (cotas) =>
  cotas.filter((c) => c.qual === 'trecho' || c.qual === 'abertura-largura').sort((a, b) => a.x - b.x);

// O `transform` da câmera da vista, e a escala dele.
const transformacaoDaVista = (pagina) =>
  pagina.evaluate(() => document.querySelector('svg.vista-da-parede g.camera').getAttribute('transform'));
const escalaDe = (transformacao) => Number(transformacao.replace(/matrix\(|\)/g, '').trim().split(/\s+/)[0]);

// Abre a vista da parede que fica no ponto do mundo (mm) `x`, `y`: toca, e "Detalhar parede" no painel.
async function abrirVistaEm(pagina, x, y) {
  await tocarMm(pagina, x, y);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
}

// O aviso da faixa da vista (o primeiro), ou `null`.
const avisoDaVista = (pagina) => avisoDaFolha(pagina);

// Ponto da parede por dentro da sala 4 x 3 m, longe das cotas (que ficam no meio de cada lado).
const POR_DENTRO_DA_PAREDE_DE_BAIXO = [-1850, -1470];

await bloco('1 parede: detalhar, cotas e aberturas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Parede-vista');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, -1000, -1500);
  await pagina.keyboard.press('Escape');
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 1000, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);

  await tocarMm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
  const painel = await pagina.locator('section[aria-label="Parede"]').innerText().catch(() => '');
  confere(painel.includes('Vista de dentro:'), '1. tocar a parede por dentro abre o painel com "Vista de dentro: ..."');
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section.vista-parede').count()) === 1, '1. "Detalhar parede" abre a vista de frente');
  await pagina.waitForTimeout(300);
  const titulo = await pagina.locator('p.titulo-da-vista').innerText().catch(() => '');
  confere(titulo.startsWith('Vista de dentro:'), `1. a vista mostra o título "Vista de dentro: ..." (${titulo})`);

  const cotas = await cotasDaVista(pagina);
  const largura = cotas.find((c) => c.qual === 'largura')?.valor;
  const soma = correnteDe(cotas).reduce((total, c) => total + c.valor, 0);
  confere(largura !== undefined && Math.abs(soma - largura) <= 1, `1. a corrente soma a largura (${soma} com ${largura})`);
  confere(cotas.some((c) => c.qual === 'pe-direito'), '1. há a cota do pé-direito');
  confere(cotas.filter((c) => c.qual === 'abertura-altura').length === 2, '1. porta e janela têm a cota de altura');
  confere(cotas.filter((c) => c.qual === 'abertura-peitoril').length === 1, '1. só a janela tem a cota de peitoril');
  await capturar(pagina, 'parede-1-vista.png');
});

await bloco('2 espelho: o mesmo trecho dos dois lados', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Espelho');
  await salaComDivisoria(pagina, { divisoria: true });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 1000);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -40, -900);

  const ladoA = await cotasDaVista(pagina);
  const trechosA = ladoA.filter((c) => c.qual === 'trecho').sort((p, q) => p.x - q.x);
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(400);
  const ladoB = await cotasDaVista(pagina);
  const trechosB = ladoB.filter((c) => c.qual === 'trecho').sort((p, q) => p.x - q.x);
  const primeiroA = trechosA[0]?.valor;
  const ultimoB = trechosB.at(-1)?.valor;
  confere(
    primeiroA !== undefined && ultimoB !== undefined && Math.abs(primeiroA - ultimoB) <= 1,
    `2. o primeiro trecho de um lado é o último do outro (${primeiroA} e ${ultimoB})`,
  );
  const valoresA = JSON.stringify(correnteDe(ladoA).map((c) => c.valor));
  const valoresB = JSON.stringify(correnteDe(ladoB).map((c) => c.valor));
  confere(valoresA !== valoresB, `2. os dois lados têm correntes diferentes (${valoresA} e ${valoresB})`);
  await capturar(pagina, 'parede-2-espelho.png');
});

await bloco('3 voltar para a planta e trocar de aba', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Voltar');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  const antes = await transformacaoDaCamera(pagina);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });
  confere((await transformacaoDaCamera(pagina)) === antes, '3. "Voltar para a planta" devolve a câmera da planta como estava');

  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section.vista-parede').count()) === 1, '3. trocar para a Planta e voltar ao Croqui mantém a vista aberta');
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });

  // (a) Ampliada, trocar de aba e voltar: a câmera é a mesma.
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const enquadrada = await transformacaoDaVista(pagina);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(200);
  const ampliada = await transformacaoDaVista(pagina);
  confere(escalaDe(ampliada) > escalaDe(enquadrada), `3a. a pinça amplia a vista antes de trocar de aba (${escalaDe(enquadrada)} para ${escalaDe(ampliada)})`);
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await transformacaoDaVista(pagina)) === ampliada,
    '3a. ampliar, trocar para a Planta e voltar ao Croqui mantém a câmera ampliada',
  );
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });

  // (b) "Ajustar" depois de ampliar, trocar de aba e voltar: a câmera é a do enquadramento, não a ampliada.
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const enquadradaB = await transformacaoDaVista(pagina);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(200);
  const ampliadaB = await transformacaoDaVista(pagina);
  confere(ampliadaB !== enquadradaB, '3b. a pinça muda a câmera antes de "Ajustar"');
  await ajustarVista(pagina);
  await pagina.waitForTimeout(300);
  confere((await transformacaoDaVista(pagina)) === enquadradaB, '3b. "Ajustar" volta ao enquadramento');
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await transformacaoDaVista(pagina)) === enquadradaB,
    '3b. "Ajustar", trocar de aba e voltar: a câmera é a do enquadramento, não a ampliada',
  );
});

// (c) Numa sala com divisória, "Ver do outro lado" mostra de novo o aviso de largura estimada: o primeiro sai
// antes (6 s), então o que aparece depois é um aviso novo.
await bloco('3c ver do outro lado mostra o aviso de novo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aviso do outro lado');
  await salaComDivisoria(pagina, { divisoria: true });
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -40, -900);
  await pagina.waitForTimeout(300);
  const primeiro = (await avisoDaVista(pagina)) ?? '';
  confere(primeiro.includes(AVISO_ESTIMADA), `3c. a divisória mostra o aviso de largura estimada ao abrir (${primeiro})`);
  await pagina.waitForTimeout(7_000);
  confere(!((await avisoDaVista(pagina)) ?? '').includes(AVISO_ESTIMADA), '3c. o primeiro aviso sai depois de 6 s');
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(300);
  const depois = (await avisoDaVista(pagina)) ?? '';
  confere(depois.includes(AVISO_ESTIMADA), `3c. "Ver do outro lado" mostra de novo o aviso de largura estimada (${depois})`);
});

await bloco('4 desfazer na vista tem limite', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Limite');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const antes = await exportarProjeto(pagina);
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  await pagina.locator('section.vista-parede').getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.waitForTimeout(300);
  const aviso = (await avisoDaVista(pagina)) ?? '';
  confere(aviso.includes('Nada mais para desfazer nesta parede. O resto se desfaz na planta.'), `4. "Desfazer" sem mudança depois de abrir mostra o limite (${aviso})`);
  const depois = await exportarProjeto(pagina);
  confere(isDeepStrictEqual(antes, depois), '4. o limite não muda a planta');
});

await bloco('5 largura estimada e travada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Estimada');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const aviso = (await avisoDaVista(pagina)) ?? '';
  confere(aviso.includes('A largura desta parede ainda é estimada. Confira na planta.'), `5. a largura estimada mostra o aviso (${aviso})`);
  const cinza = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura');
  confere(cinza?.estimada === true, '5. a cota da largura sai cinza');

  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });
  // A cota da parede de baixo (4000 mm, com as décimas do desenho) é a que está mais embaixo na folha.
  let caixa = null;
  for (const texto of await pagina.locator('g.cotas g.cota text.cota-valor').filter({ hasText: /^400\d$/ }).all()) {
    const b = await texto.boundingBox();
    if (b && (!caixa || b.y > caixa.y)) caixa = b;
  }
  if (!caixa) throw new Error('a cota da parede de baixo (400x mm) não está na folha');
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);

  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const aviso2 = (await avisoDaVista(pagina)) ?? '';
  confere(!aviso2.includes('ainda é estimada'), `5. com a medida travada, o aviso some (${aviso2})`);
  const cheia = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura');
  confere(cheia?.estimada === false, '5. com a medida travada, a cota sai em cor cheia');
});

await bloco('6 gestos da vista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Gestos');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const inicial = await transformacaoDaVista(pagina);
  const caixa = await pagina.locator('svg.vista-da-parede').boundingBox();
  const cx = caixa.x + caixa.width / 2;
  const cy = caixa.y + caixa.height / 2;

  await enviar(pagina, arrastePx(1, 'touch', [cx, cy], [cx + 120, cy + 60]));
  await enviar(pagina, [{ t: 'pointerup', id: 1, tipo: 'touch', x: cx + 120, y: cy + 60 }]);
  const arrastada = await transformacaoDaVista(pagina);
  confere(arrastada !== inicial, '6. um dedo arrasta a câmera da vista');

  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: cx - 40, y: cy },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: cx + 40, y: cy },
    { t: 'pointermove', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointermove', id: 2, tipo: 'touch', x: cx + 120, y: cy },
    { t: 'pointerup', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointerup', id: 2, tipo: 'touch', x: cx + 120, y: cy },
  ]);
  const ampliada = await transformacaoDaVista(pagina);
  confere(escalaDe(ampliada) > escalaDe(arrastada), '6. a pinça amplia a vista');

  const paredesAntes = Object.keys((await exportarProjeto(pagina)).paredes).length;
  await enviar(pagina, arrastePx(3, 'pen', [cx, cy], [cx + 200, cy + 100]));
  await enviar(pagina, [{ t: 'pointerup', id: 3, tipo: 'pen', x: cx + 200, y: cy + 100 }]);
  await pagina.waitForTimeout(200);
  const paredesDepois = Object.keys((await exportarProjeto(pagina)).paredes).length;
  confere(paredesAntes === paredesDepois, `6. a caneta não cria parede na vista (${paredesAntes} e ${paredesDepois})`);

  await ajustarVista(pagina);
  await pagina.waitForTimeout(200);
  confere((await transformacaoDaVista(pagina)) === inicial, '6. "Ajustar" volta ao enquadramento da abertura');
});

async function ajustarVista(pagina) {
  await pagina.locator('section.vista-parede').getByRole('button', { name: 'Ajustar', exact: true }).click();
}

await bloco('7 layout nas duas orientações', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  // Porta a 97 mm do canto (o trecho até ela não cabe na linha e sai com chamada) e uma janela no meio.
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1519, -1500);
  await pagina.keyboard.press('Escape');
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 0, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  for (const [largura, altura, captura] of [
    [1180, 820, 'parede-7-paisagem.png'],
    [820, 1180, 'parede-7-retrato.png'],
  ]) {
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    const cotas = await cotasDaVista(pagina);
    const medidas = await pagina.evaluate(() => {
      const svg = document.querySelector('svg.vista-da-parede');
      const f = svg.getBoundingClientRect();
      const cam = svg.querySelector('g.camera').getAttribute('transform').replace(/matrix\(|\)/g, '').trim().split(/\s+/).map(Number);
      const mini = document.querySelector('svg.miniatura-da-parede')?.getBoundingClientRect();
      const textos = [...svg.querySelectorAll('text.cota-valor')].map((t) => {
        const r = t.getBoundingClientRect();
        return { l: r.left, r: r.right, t: r.top, b: r.bottom };
      });
      return {
        folha: { l: f.left, r: f.right, t: f.top, b: f.bottom },
        escala: cam[0],
        ex: cam[4],
        fy: cam[5],
        mini: mini ? { l: mini.left, r: mini.right, t: mini.top, b: mini.bottom } : null,
        textos,
        semRolagem: document.documentElement.scrollWidth <= window.innerWidth + 1,
      };
    });
    const largura_mm = cotas.find((c) => c.qual === 'largura')?.valor ?? 4000;
    const altura_mm = cotas.find((c) => c.qual === 'pe-direito')?.valor ?? 2700;
    // A parede na tela: x de 0 a largura, z de 0 a altura (o desenho tem Y para baixo: y = -z).
    const parede = {
      l: medidas.folha.l + medidas.ex,
      r: medidas.folha.l + medidas.ex + medidas.escala * largura_mm,
      t: medidas.folha.t + medidas.fy - medidas.escala * altura_mm,
      b: medidas.folha.t + medidas.fy,
    };
    if (medidas.mini) {
      const m = medidas.mini;
      const cruza = m.l < parede.r && m.r > parede.l && m.t < parede.b && m.b > parede.t;
      confere(!cruza, `7. ${largura}x${altura}: nada da parede debaixo da miniatura`);
    } else {
      confere(false, `7. ${largura}x${altura}: a miniatura está na tela`);
    }
    const fora = medidas.textos.filter(
      (t) => t.l < medidas.folha.l - 1 || t.r > medidas.folha.r + 1 || t.t < medidas.folha.t - 1 || t.b > medidas.folha.b + 1,
    );
    confere(fora.length === 0 && medidas.textos.length > 0, `7. ${largura}x${altura}: todos os textos de cota dentro da folha (${fora.length} fora de ${medidas.textos.length})`);
    confere(medidas.semRolagem, `7. ${largura}x${altura}: sem rolagem lateral`);
    const chamadas = await pagina.locator('section.vista-parede line.cota-chamada').count();
    confere(chamadas > 0, `7. ${largura}x${altura}: há cotas com chamada (${chamadas})`);
    await capturar(pagina, captura);
  }
});

await bloco('8 obra com móveis, sem nível', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', await readFile(OBRA))]);
  await esperarTexto(pagina, 'guardado neste iPad', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina
    .locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') })
    .getByRole('button', { name: /^Abrir/ })
    .click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  // Uma parede com abertura, tocada num trecho sem abertura.
  const projeto = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  const aberturas = Object.values(projeto.aberturas);
  const comAbertura = aberturas[0] ? projeto.paredes[aberturas[0].parede] : null;
  const abertura = aberturas[0];
  if (!comAbertura) {
    confere(false, '8. a obra tem uma parede com abertura');
  } else {
    const { inicio, fim } = comAbertura;
    const comprimento = Math.hypot(fim.x - inicio.x, fim.y - inicio.y);
    const fracao = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9].find((f) => {
      const s = f * comprimento;
      return Math.abs(s - (abertura.posicao + abertura.largura / 2)) > abertura.largura / 2 + 200;
    });
    if (fracao === undefined) {
      confere(false, '8. a parede da obra tem trecho livre para tocar');
    } else {
      const x = inicio.x + (fim.x - inicio.x) * fracao;
      const y = inicio.y + (fim.y - inicio.y) * fracao;
      await tocarMm(pagina, x, y);
      await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
      await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
      await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
      confere((await pagina.locator('section.vista-parede').count()) === 1, '8. a parede da obra com abertura abre a vista');
      const titulo = await pagina.locator('p.titulo-da-vista').innerText().catch(() => '');
      confere(titulo.length > 0, `8. a vista tem título (${titulo})`);
      const cotas = await cotasDaVista(pagina);
      confere(cotas.length > 0, `8. a vista tem cotas (${cotas.length})`);
      const formas = await pagina.getAttribute('image.desenho-da-parede', 'data-formas').catch(() => null);
      confere(formas !== null && Number(formas) > 0, `8. o desenho da parede tem formas (${formas})`);
      await capturar(pagina, 'parede-8-obra.png');
    }
  }
});

await bloco('9 parede que saiu do desenho', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saiu');
  await salaComDivisoria(pagina, { divisoria: true });
  // Desfaz a divisória: a parede de baixo volta inteira.
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  // Refazer põe a divisória de volta: a parede que a vista mostra foi dividida e já não é a mesma.
  await botaoDaVista(pagina, /^Refazer/).click();
  await esperarTexto(pagina, 'Esta parede saiu do desenho. Voltamos para a planta.', 10_000).catch(() => {});
  await pagina.waitForTimeout(300);
  const faixa = await textoDaFaixa(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 0 && faixa.includes('Esta parede saiu do desenho. Voltamos para a planta.'),
    `9. "Refazer" leva à planta com "Esta parede saiu do desenho. Voltamos para a planta." (${faixa})`,
  );
});

await bloco('10 desfazer dentro da vista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Limite na vista');
  await tracar(pagina, RETANGULO);
  await tracar(pagina, SOLTA, { id: 2 });
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const n0 = await contarParedes(pagina);
  await botaoDaVista(pagina, /^Refazer/).click();
  await pagina.waitForTimeout(300);
  const n1 = await contarParedes(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && n1 === n0 + 1,
    `10. "Refazer" traz a solta e a vista continua (${n0} e ${n1} paredes)`,
  );
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n2 = await contarParedes(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && n2 === n0,
    `10. "Desfazer" tira a solta e a vista continua (${n2} paredes)`,
  );
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n3 = await contarParedes(pagina);
  const aviso = await textoDaFaixa(pagina);
  confere(aviso.includes(MSG_LIMITE) && n3 === n2, `10. "Desfazer" de novo mostra o limite e não muda a contagem (${n3} paredes, ${aviso})`);
});

await bloco('11 desfazer dentro da vista, com o outro lado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Outro lado na vista');
  await salaComDivisoria(pagina, { divisoria: true });
  await tracar(pagina, SOLTA, { id: 3 });
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(200);
  // A divisória, do lado esquerdo; "Ver do outro lado" no meio.
  await abrirVistaEm(pagina, -40, -900);
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(300);
  const n0 = await contarParedes(pagina);
  await botaoDaVista(pagina, /^Refazer/).click();
  await pagina.waitForTimeout(300);
  const n1 = await contarParedes(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && n1 === n0 + 1,
    `11. "Refazer" traz a solta e a vista do outro lado continua (${n0} e ${n1} paredes)`,
  );
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n2 = await contarParedes(pagina);
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n3 = await contarParedes(pagina);
  const aviso = await textoDaFaixa(pagina);
  confere(
    n2 === n0 && aviso.includes(MSG_LIMITE) && n3 === n2,
    `11. "Desfazer" tira a solta, e o de novo mostra o limite sem mudar a contagem (${n2} e ${n3}, ${aviso})`,
  );
});

await bloco('12 a câmera sobrevive a Salvar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Camera');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  // O aviso da abertura (a largura estimada) sai em 6 s; só então a pessoa mexe e salva.
  await pagina.waitForTimeout(7_000);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(200);
  const ampliada = await transformacaoDaVista(pagina);
  await botaoDaVista(pagina, /^Salvar/).click();
  await pagina.waitForTimeout(800);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await transformacaoDaVista(pagina)) === ampliada,
    '12. "Salvar" mantém a vista aberta e a câmera ampliada',
  );
  const aviso = await textoDaFaixa(pagina);
  confere(!aviso.includes('ainda é estimada'), `12. o aviso da abertura não repete depois de "Salvar" (${aviso})`);
});

await bloco('13 parede solta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Solta');
  await tracar(pagina, SOLTA);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, 5750, 0);
  await pagina.waitForTimeout(300);
  const titulo = await pagina.locator('p.titulo-da-vista').innerText().catch(() => '');
  confere(titulo === 'Parede solta', `13. o título da solta é "Parede solta" (${titulo})`);
  const aviso = await textoDaFaixa(pagina);
  confere(
    aviso.includes('Parede solta: as medidas até as pontas vão pelo eixo da parede, não pela face.'),
    `13. a faixa diz que a medida vai pelo eixo (${aviso})`,
  );
  const textos = await pagina.$$eval('section.vista-parede text.cota-valor', (els) => els.map((e) => e.textContent));
  confere(textos.some((t) => t.includes('eixo')), `13. a cota da largura leva "eixo" (${textos.join(' | ')})`);
  const cinza = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura');
  confere(cinza?.estimada === true, '13. a cota da solta sai cinza');
  await capturar(pagina, 'parede-13-solta.png');
});

await navegador.close();
servidor.close();

confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nteste da parede vista de frente no iPad: tudo certo');
