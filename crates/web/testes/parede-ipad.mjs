// Teste de navegador da parede de frente no iPad (contrato B2, etapa 5a): a barra da esquerda, a planta pequena, o zoom,
// o "Mais" do cabeçalho, o dedo, os tipos de ponto, as saídas com medida digitada, o painel, os avisos e o "Ver do outro
// lado". Serve o dist do trunk e abre uma página por bloco (até 3 ao mesmo tempo), em 1180 x 820, 820 x 1180 e 1024 x 690
// (salvo o que disser outra coisa). Confere:
//   1 disposição: body com "nova" e "tablet"; a página não rola; na vista há "Marcar ponto" (texto "Ponto"), "Desenhar
//     móvel", "Voltar para a planta", "Afastar", "Aproximar" e "Ajustar"; a seta do cabeçalho se chama "Projetos"; cada
//     botão da vista, do cabeçalho e das abas tem 44 x 44 px (tolerância 0,5) e o toque no centro acha o próprio; a planta
//     pequena (156 x 116) começa 0 a 20 px abaixo da barra, fica inteira na janela, alinhada à barra (esquerda, 1 px) e
//     não cruza a folha; o título fica acima da folha e não cruza as abas nem o rodapé. (captura)
//   2 zoom: "Aproximar" multiplica a escala por 1,25 (0,1%) e o meio da folha fica parado (0,5 px); "Afastar" volta;
//     "Ajustar" volta à câmera da abertura; ida à Planta e volta mantém a câmera ampliada; "Aproximar" até desligar (2 px
//     por mm) e "Afastar" até desligar (0,005 px por mm); com 850 digitado, "Aproximar" mantém o painel e o 850.
//   3 Mais: abre pelo cabeçalho (aria-expanded true); tem "Desenhar com o dedo", "Exportar" e "Renomear"; não tem
//     "Ajustar" nem "Como desenhar"; cabe na janela; fecha pelo botão, por Esc e por "Fechar"; tocar numa abertura fecha
//     o "Mais" e abre o painel dela; com 850 digitado, recusa (a frase FRASE_70 no painel, o 850 fica); com o "Móvel
//     novo" aberto, recusa e a prévia fica; ir à Planta com o "Mais" aberto o fecha. (captura)
//   4 virar (só 1180 x 820): com o "Mais" aberto, 402 x 874 mantém o painel e ganha "Ajustar"; de volta a 1180 x 820
//     o painel continua e não tem "Ajustar".
//   5 dedo: com o dedo desligado, "Desenhar móvel" mostra "Dedo desligado. Ligar" embaixo; a folha não muda de tamanho;
//     o toque nele liga o dedo e ele some; "Parar de desenhar móvel" desliga.
//   6 ponto armado: em 1024 x 690, cada um dos 17 tipos da grade arma e o nome cabe no botão (scrollHeight e scrollWidth
//     do span) e termina em "×"; nos outros tamanhos, só "Tomada de uso específico".
//   7 sair: com 850 digitado, "Projetos" e "Voltar para a planta" recusam (frase e 850 no painel; a vista continua);
//     sem número, "Projetos" vai à lista, e reabrir o projeto volta à parede de frente; "Voltar para a planta" volta ao
//     croqui.
//   8 Esc com a lista: com 850 digitado, abre a lista pelo nome do projeto; o primeiro Esc fecha só a lista (o painel e
//     o 850 ficam); o segundo fecha o painel.
//   9 painel e avisos: deitado, o painel fica à direita da folha (não a cruza) e a folha não muda de tamanho; em pé, o
//     painel fica inteiro na janela e não cobre "Voltar para a planta"; a faixa de aviso fica centrada na folha (2 px)
//     sem painel. (captura)
//   10 outro lado (1180 x 820 e 1024 x 690): a barra tem 3 botões; a planta pequena continua abaixo da barra (0 a 20 px)
//     e inteira na janela; "Ver do outro lado" troca o título.
//   11 Ir para a planta (1180 x 820 e 402 x 874): com 850 digitado e "Do canto direito" ativo (largura estimada), recusa;
//     sem número, volta ao croqui.
//   12 girar: 1180 x 820, 820 x 1180, 402 x 874 e de volta: o painel com 850 fica, e "Projetos" ainda recusa; o "Móvel
//     novo" e a prévia também ficam.
//   13 outro lado com número (1180 x 820 e 874 x 402; com o celular em pé o painel cobre a barra): com 850 digitado, "Ver do outro lado" recusa.
//
// Uso (depois de `trunk build --release` em crates/web):
//   cd /home/user/moveis-cad/crates/web && AXIORDOS_DIST=/tmp/dist-5g AXIORDOS_CAPTURAS=/tmp/cap-pi NODE_PATH=/opt/node-tools/node_modules node testes/parede-ipad.mjs
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist), AXIORDOS_CAPTURAS (pasta das capturas; padrão /tmp) e
// AXIORDOS_SO (só os blocos cujo nome começa por ele, por exemplo "6"; nenhum bloco rodado é falha).
// Sai com código 1 se algo falhar, com erro no console ou com exceção na página.

import { createServer } from 'node:http';
import { readFile, stat, mkdir } from 'node:fs/promises';
import { extname, join, normalize, dirname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';
const SO = process.env.AXIORDOS_SO ?? '';

const TAMANHOS = [[1180, 820], [820, 1180], [1024, 690]];
const PARALELO = 3;
const FRASE_70 = 'Confirme ou cancele a medida primeiro.';
const AVISO_ESTIMADA = 'A largura desta parede ainda é estimada. Confira na planta.';
const TIPOS_DA_GRADE = [
  'Tomada baixa', 'Tomada média', 'Tomada alta', 'Tomada de uso específico', 'Interruptor', 'Interruptor paralelo',
  'Ponto de luz na parede', 'Arandela', 'Água fria', 'Água quente', 'Esgoto', 'Gás', 'Registro de água', 'Registro de gás',
  'Ar-condicionado', 'Dados', 'TV',
];
const RETANGULO = [[-2000, -1500], [2000, -1500], [2000, 1500], [-2000, 1500], [-2000, -1500]];
const DIVISORIA = [[0, -1500], [0, 1500]];
const CONTORNO_BALCAO_EXATO = [[503.4, 42], [1303.4, 42], [1303.4, 866.6], [503.4, 866.6], [503.4, 42]];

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

// As flags do WebGPU por software (as mesmas de `parede.mjs`): a página precisa delas para carregar a aba 3D.
const ARGS_WEBGPU = [
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,SkipGpuWatchdog',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--use-angle=vulkan',
];

// A armação do `ipad.mjs` (servidor, `confere`, erros do console): copiada, sem alterar nada.
const falhas = [];
function confere(condicao, descricao) {
  console.log(`${condicao ? 'ok   ' : 'FALHA'} ${descricao}`);
  if (!condicao) falhas.push(descricao);
}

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

const arred = (n) => (n == null ? '-' : Math.round(n * 10) / 10);

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });

// Um contexto por tarefa: cada uma começa com o armazenamento vazio. Sem movimento (a passagem nem começa).
async function novoContexto(largura, altura) {
  return navegador.newContext({
    viewport: { width: largura, height: altura },
    deviceScaleFactor: 1,
    isMobile: true,
    hasTouch: true,
    acceptDownloads: true,
    reducedMotion: 'reduce',
  });
}

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
  return pagina;
}

async function novoProjeto(pagina, nome) {
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  await pagina.locator('section.novo-projeto input.campo').fill(nome);
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
}

// Volta à lista e abre o projeto pelo nome (o botão é "Abrir" ou "Ir para o projeto").
async function abrirDaLista(pagina, nome) {
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 20_000 });
  const linha = pagina.locator('article.projeto', { has: pagina.locator(`h3:text-is("${nome}")`) });
  await linha.getByRole('button', { name: /^(Abrir|Ir para o projeto)$/ }).click();
}

const aba = (pagina, nome) => pagina.getByRole('tab', { name: nome, exact: true });
const vista = (pagina) => pagina.locator('section.vista-parede');
const botaoDaVista = (pagina, nome) => vista(pagina).getByRole('button', { name: nome, exact: true });
const painelDaVista = (pagina) => pagina.locator('section.painel-croqui');
const painelMais = (pagina) => pagina.locator('section.mais-do-projeto, section[aria-label="Mais"]');
const campoDoPainel = (pagina, nome) =>
  painelDaVista(pagina).locator('button.campo-medida').filter({ hasText: `${nome} (mm)` });
const textoDoPainel = (pagina) => painelDaVista(pagina).innerText().catch(() => '');
const botaoDoPainel = (pagina, nome) => painelDaVista(pagina).getByRole('button', { name: nome, exact: true });

async function esperarPainel(pagina) {
  await pagina.waitForSelector('section.painel-croqui', { timeout: 8_000 });
}

// `true` se o painel fecha (ou já estava fechado) em até 3 s.
async function painelSumiu(pagina) {
  return pagina
    .waitForSelector('section.painel-croqui', { state: 'detached', timeout: 3_000 })
    .then(() => true, () => false);
}

// Caixa de um elemento em px da janela (`null` se não está na tela).
async function caixa(localizador) {
  return localizador.evaluate((el) => {
    const b = el.getBoundingClientRect();
    return { esq: b.left, dir: b.right, topo: b.top, base: b.bottom, larg: b.width, alt: b.height };
  });
}

function cruza(a, b, tol = 0.5) {
  return Math.min(a.dir, b.dir) - Math.max(a.esq, b.esq) > tol && Math.min(a.base, b.base) - Math.max(a.topo, b.topo) > tol;
}

// Toques em px (o `tocarPx` e o `tocarMm` do `parede.mjs`).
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

async function tocarPx(pagina, x, y, tipo = 'touch', id = 1) {
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x, y },
    { t: 'pointerup', id, tipo, x, y },
  ]);
}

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
    return { a, d, e, f, esquerda: r.left + svg.clientLeft, topo: r.top + svg.clientTop };
  });
}

function naTela(cam, x, y) {
  return [cam.esquerda + cam.a * x + cam.e, cam.topo + cam.d * -y + cam.f];
}

async function tocarMm(pagina, x, y, tipo = 'touch') {
  const cam = await camera(pagina);
  const [px, py] = naTela(cam, x, y);
  await tocarPx(pagina, px, py, tipo);
}

// A folha da vista, com a câmera dela: o `a` (escala), `e` e `f` do `matrix`, e a caixa do svg.
async function camVista(pagina) {
  return pagina.evaluate(() => {
    const svg = document.querySelector('svg.vista-da-parede');
    const r = svg.getBoundingClientRect();
    const [a, , , d, e, f] = svg
      .querySelector('g.camera')
      .getAttribute('transform')
      .replace(/matrix\(|\)/g, '')
      .trim()
      .split(/[\s,]+/)
      .map(Number);
    return { a, d, e, f, esq: r.left, topo: r.top, larg: r.width, alt: r.height };
  });
}

// Espera a câmera da vista passar pelo teste (até `limite` ms) e devolve a última leitura.
async function esperarVista(pagina, pronto, limite = 5_000) {
  const fim = Date.now() + limite;
  let c = await camVista(pagina);
  while (!pronto(c) && Date.now() < fim) {
    await pagina.waitForTimeout(80);
    c = await camVista(pagina);
  }
  return c;
}

// Os eventos de um traço pelos pontos `[x, z]` em mm da vista (o `eventosDoRisco` do `parede.mjs`).
async function riscarNaVista(pagina, pontosMm, { tremor = true, tipo = 'pen', id = 1 } = {}) {
  const { esquerda, topo, a } = await pagina.evaluate(() => {
    const svg = document.querySelector('svg.vista-da-parede');
    const r = svg.getBoundingClientRect();
    const [escala, , , , e, f] = svg
      .querySelector('g.camera')
      .getAttribute('transform')
      .replace(/matrix\(|\)/g, '')
      .trim()
      .split(/\s+/)
      .map(Number);
    return { esquerda: r.left + svg.clientLeft + e, topo: r.top + svg.clientTop + f, a: escala };
  });
  let semente = tipo === 'touch' ? 9 : 7;
  const sortear = () => {
    semente = (semente * 1103515245 + 12345) % 2147483648;
    return (semente / 2147483648) * 3 - 1.5;
  };
  const naTelaDaVista = ([x, z]) => [esquerda + a * x, topo - a * z];
  const pontos = [];
  for (let i = 0; i < pontosMm.length - 1; i++) {
    const [x0, z0] = pontosMm[i];
    const [x1, z1] = pontosMm[i + 1];
    for (let k = 0; k < 6; k++) {
      const t = k / 6;
      const [px, py] = naTelaDaVista([x0 + (x1 - x0) * t, z0 + (z1 - z0) * t]);
      pontos.push(tremor ? [px + sortear(), py + sortear()] : [px, py]);
    }
  }
  pontos.push(naTelaDaVista(pontosMm.at(-1)));
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x: pontos[0][0], y: pontos[0][1] },
    ...pontos.slice(1).map(([x, y]) => ({ t: 'pointermove', id, tipo, x, y })),
    { t: 'pointerup', id, tipo, x: pontos.at(-1)[0], y: pontos.at(-1)[1] },
  ]);
}

// Traço de sala (o `tracar` do `parede.mjs`, com o tremor de 1,5 px): a planta, com a câmera da folha.
async function tracar(pagina, pontosMm, { tipo = 'pen', id = 1 } = {}) {
  const cam = await camera(pagina);
  let semente = 7 + id;
  const tremor = () => {
    semente = (semente * 1103515245 + 12345) % 2147483648;
    return (semente / 2147483648) * 3 - 1.5;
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

async function ajustar(pagina) {
  await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
}

// No iPad a folha é estreita: se os botões de zoom estão na tela, toca em "Aproximar" uma vez antes de traçar.
async function aproximarSePreciso(pagina) {
  if ((await pagina.locator('.zoom-do-pe').count()) > 0) {
    await pagina.getByRole('button', { name: 'Aproximar', exact: true }).click();
  }
}

const ferramenta = (pagina, nome) => pagina.getByRole('radio', { name: nome, exact: true });

async function salaComDivisoria(pagina, { divisoria = true } = {}) {
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  if (divisoria) await tracar(pagina, DIVISORIA, { id: 2 });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
}

async function semCamada(pagina) {
  await pagina.waitForFunction(() => document.querySelector('.camada-da-passagem') === null, undefined, { timeout: 5_000 });
}

// Abre a vista da parede que fica no ponto do mundo (mm) `x`, `y`: toca, e "Detalhar parede" no painel.
async function abrirVistaEm(pagina, x, y) {
  await tocarMm(pagina, x, y);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  await semCamada(pagina);
}

// Sala retangular, uma janela tocada na parede de baixo em `x` mm, e a vista dessa parede aberta por dentro.
async function salaComAbertura(pagina, nome, x) {
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, nome).click();
  await tocarMm(pagina, x, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  await pagina.waitForTimeout(300);
}

// As cotas de um tipo na vista, da esquerda para a direita (o `cotasDe` do `parede.mjs`).
async function cotasDe(pagina, qual) {
  const lista = await pagina.$$eval(`section.vista-parede g.cotas g.cota[data-cota="${qual}"] text.cota-valor`, (els) =>
    els.map((e) => {
      const r = e.getBoundingClientRect();
      return { texto: e.textContent, x: r.left + r.width / 2, y: r.top + r.height / 2 };
    }),
  );
  return lista
    .map((c) => ({ ...c, valor: Number(c.texto.replace(',', '.').replace(/[^0-9.-]/g, '')) }))
    .sort((a, b) => a.x - b.x);
}

// Toca no meio do corpo da primeira abertura da vista (o `tocarCorpoDaAbertura` do `parede.mjs`).
async function tocarCorpoDaAbertura(pagina) {
  const d = (await cotasDe(pagina, 'trecho'))[0].valor;
  const l = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  const p = (await cotasDe(pagina, 'abertura-peitoril'))[0]?.valor ?? 0;
  const h = (await cotasDe(pagina, 'abertura-altura'))[0].valor;
  const cam = await camVista(pagina);
  const x = cam.esq + cam.e + cam.a * (d + l / 2);
  const y = cam.topo + cam.f - cam.a * (p + h / 2);
  await tocarPx(pagina, x, y);
}

// Digita um número no teclado da medida do painel (`,` para o ponto).
async function digitarNoTeclado(pagina, texto) {
  const teclado = pagina.getByRole('group', { name: 'Teclado da medida' });
  for (const c of texto) {
    await teclado.getByRole('button', { name: c === '.' ? ',' : c, exact: true }).click();
  }
}

// Geometria da barra, da planta pequena, da folha, do título, das abas, do rodapé e da janela.
async function geometria(pagina) {
  return pagina.evaluate(() => {
    const caixaDe = (sel) => {
      const el = document.querySelector(sel);
      if (!el || el.getClientRects().length === 0) return null;
      const b = el.getBoundingClientRect();
      return { esq: b.left, dir: b.right, topo: b.top, base: b.bottom, larg: b.width, alt: b.height };
    };
    return {
      mini: caixaDe('.miniatura-da-parede'),
      barra: caixaDe('section.vista-parede .ferramentas-do-lado'),
      folha: caixaDe('svg.vista-da-parede'),
      titulo: caixaDe('.titulo-do-tablet'),
      abas: caixaDe('nav.abas'),
      rodape: caixaDe('footer.rodape'),
      janela: { w: window.innerWidth, h: window.innerHeight },
    };
  });
}

// A planta pequena: 156 x 116, 0 a 20 px abaixo da barra, inteira na janela, alinhada à barra e sem cruzar a folha.
function conferePlantaPequena(g, rot) {
  const m = g.mini;
  const b = g.barra;
  const j = g.janela;
  confere(!!m && Math.abs(m.larg - 156) <= 0.5 && Math.abs(m.alt - 116) <= 0.5, `${rot}: a planta pequena é de 156 x 116 (${m ? `${arred(m.larg)} x ${arred(m.alt)}` : 'sumiu'})`);
  if (!m || !b) return;
  const vao = m.topo - b.base;
  confere(vao >= 0 && vao <= 20, `${rot}: a planta pequena começa abaixo da barra (vão ${arred(vao)} px)`);
  confere(m.esq >= 0 && m.dir <= j.w && m.topo >= 0 && m.base <= j.h, `${rot}: a planta pequena inteira na janela`);
  confere(Math.abs(m.esq - b.esq) <= 1, `${rot}: a planta pequena alinhada à barra (esquerda ${arred(m.esq)}, barra ${arred(b.esq)})`);
  confere(!g.folha || !cruza(m, g.folha), `${rot}: a planta pequena não cruza a folha`);
}

// --- 1 disposição -----------------------------------------------------------------------------------------------
async function disposicao(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} disposição`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Disposicao');
  await salaComAbertura(pagina, 'Janela', 0);
  await pagina.screenshot({ path: join(CAPTURAS, `parede-ipad-1-disposicao-${largura}x${altura}.png`) });

  const corpo = await pagina.evaluate(() => ({
    nova: document.body.classList.contains('nova'),
    tablet: document.body.classList.contains('tablet'),
  }));
  confere(corpo.nova && corpo.tablet, `${rot}: body com "nova" e "tablet" (${JSON.stringify(corpo)})`);

  const rolagem = await pagina.evaluate(() => document.scrollingElement.scrollHeight - window.innerHeight);
  confere(rolagem <= 0, `${rot}: a página não rola (${arred(rolagem)} px a mais)`);

  const nomes = ['Marcar ponto', 'Desenhar móvel', 'Voltar para a planta', 'Afastar', 'Aproximar', 'Ajustar'];
  const faltam = [];
  for (const nome of nomes) if ((await botaoDaVista(pagina, nome).count()) !== 1) faltam.push(nome);
  confere(faltam.length === 0, `${rot}: na vista há os botões da barra, do título e do zoom (faltam: ${faltam.join(', ') || 'nenhum'})`);

  const textoDoPonto = await vista(pagina).locator('.ferramentas-do-lado button[aria-label="Marcar ponto"] span').innerText().catch(() => '');
  confere(textoDoPonto === 'Ponto', `${rot}: o botão do ponto mostra "Ponto" (${textoDoPonto})`);
  confere((await pagina.getByRole('button', { name: 'Projetos', exact: true }).count()) === 1, `${rot}: a seta do cabeçalho se chama "Projetos"`);

  const alvos = await pagina.evaluate(() =>
    [...document.querySelectorAll('header button, [role="tab"], section.vista-parede button')]
      .filter((el) => el.getClientRects().length > 0)
      .map((el) => {
        const b = el.getBoundingClientRect();
        const alvo = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
        return {
          rotulo: el.getAttribute('aria-label') ?? el.textContent.trim(),
          larg: b.width,
          alt: b.height,
          proprio: !!alvo && (el === alvo || el.contains(alvo)),
        };
      }),
  );
  const pequenos = alvos.filter((b) => b.larg < 43.5 || b.alt < 43.5).map((b) => `${b.rotulo} ${arred(b.larg)} x ${arred(b.alt)}`);
  confere(alvos.length > 0 && pequenos.length === 0, `${rot}: botões do cabeçalho, abas e vista com 44 x 44 px (${pequenos.length ? 'pequenos: ' + pequenos.join(', ') : alvos.length + ' botões'})`);
  const semToque = alvos.filter((b) => !b.proprio).map((b) => b.rotulo);
  confere(semToque.length === 0, `${rot}: o toque no centro de cada botão acha o próprio (${semToque.length ? 'não acha: ' + semToque.join(', ') : 'todos acham'})`);

  const g = await geometria(pagina);
  conferePlantaPequena(g, rot);
  if (g.titulo && g.folha) {
    confere(g.titulo.base <= g.folha.topo + 0.5, `${rot}: o título fica acima da folha`);
    confere(!g.abas || !cruza(g.titulo, g.abas), `${rot}: o título não cruza as abas`);
    confere(!g.rodape || !cruza(g.titulo, g.rodape), `${rot}: o título não cruza o rodapé`);
  } else {
    confere(false, `${rot}: o título ou a folha não estão na tela`);
  }
}

// --- 2 zoom -----------------------------------------------------------------------------------------------------
async function zoom(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} zoom`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Zoom parede');
  await salaComAbertura(pagina, 'Janela', 0);
  const inicial = await camVista(pagina);
  const aproximar = botaoDaVista(pagina, 'Aproximar');
  const afastar = botaoDaVista(pagina, 'Afastar');
  const ajustarBotao = botaoDaVista(pagina, 'Ajustar');

  // O ponto do meio da folha, em mm da vista (sob a câmera inicial), tem de ficar no mesmo lugar da tela.
  const meio = { x: inicial.esq + inicial.larg / 2, y: inicial.topo + inicial.alt / 2 };
  const mm = { x: (meio.x - inicial.esq - inicial.e) / inicial.a, z: (inicial.topo + inicial.f - meio.y) / inicial.a };

  await aproximar.click();
  const depois = await esperarVista(pagina, (c) => Math.abs(c.a - inicial.a) > 1e-6 * inicial.a);
  const razao = depois.a / inicial.a;
  confere(Math.abs(razao - 1.25) <= 0.00125, `${rot}: "Aproximar" multiplica a escala por 1,25 (x ${razao.toFixed(4)})`);
  const sx = depois.esq + depois.e + depois.a * mm.x;
  const sy = depois.topo + depois.f - depois.a * mm.z;
  confere(Math.abs(sx - meio.x) <= 0.5 && Math.abs(sy - meio.y) <= 0.5, `${rot}: o meio da folha fica parado (${arred(sx - meio.x)} e ${arred(sy - meio.y)} px)`);

  await afastar.click();
  const volta = await esperarVista(pagina, (c) => Math.abs(c.a - inicial.a) <= 0.001 * inicial.a);
  confere(Math.abs(volta.a - inicial.a) <= 0.001 * inicial.a, `${rot}: "Afastar" volta à escala de antes (x ${(volta.a / inicial.a).toFixed(4)})`);

  // "Ajustar" volta à câmera da abertura.
  await aproximar.click();
  await aproximar.click();
  await esperarVista(pagina, (c) => c.a > inicial.a * 1.2);
  await ajustarBotao.click();
  const ajustada = await esperarVista(pagina, (c) => Math.abs(c.a - inicial.a) <= 0.001 * inicial.a && Math.abs(c.e - inicial.e) <= 0.5 && Math.abs(c.f - inicial.f) <= 0.5);
  confere(
    Math.abs(ajustada.a - inicial.a) <= 0.001 * inicial.a && Math.abs(ajustada.e - inicial.e) <= 0.5 && Math.abs(ajustada.f - inicial.f) <= 0.5,
    `${rot}: "Ajustar" volta à câmera da abertura (escala x ${(ajustada.a / inicial.a).toFixed(4)})`,
  );

  // Ida à Planta e volta: a câmera ampliada fica.
  await aproximar.click();
  const ampliada = await esperarVista(pagina, (c) => c.a > inicial.a * 1.2);
  await aba(pagina, 'Planta').click();
  await pagina.waitForSelector('.palco', { timeout: 30_000 });
  await aba(pagina, 'Croqui').click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 30_000 });
  const depoisDaPlanta = await esperarVista(pagina, (c) => Math.abs(c.a - ampliada.a) <= 0.001 * ampliada.a);
  confere(Math.abs(depoisDaPlanta.a - ampliada.a) <= 0.001 * ampliada.a, `${rot}: ida à Planta e volta mantém a câmera ampliada (x ${(depoisDaPlanta.a / inicial.a).toFixed(4)})`);

  // "Aproximar" até desligar (no máximo 60 toques); depois a escala não muda.
  let vezes = 0;
  while (!(await aproximar.isDisabled()) && vezes < 60) {
    await aproximar.click();
    vezes++;
    await pagina.waitForTimeout(80);
  }
  await pagina.waitForTimeout(300);
  const fim = await camVista(pagina);
  await aproximar.click({ force: true });
  await pagina.waitForTimeout(300);
  const aposOToque = await camVista(pagina);
  confere(
    (await aproximar.isDisabled()) && vezes < 60,
    `${rot}: "Aproximar" desliga (${vezes} toques, escala x ${(fim.a / inicial.a).toFixed(3)})`,
  );
  confere(
    Math.abs(fim.a - 2) <= 1e-6 && Math.abs(aposOToque.a - fim.a) <= 1e-9,
    `${rot}: "Aproximar" para na escala máxima (2 px por mm), e tocar no botão desligado não a muda (${fim.a} e ${aposOToque.a})`,
  );

  // "Afastar" até desligar: para na escala mínima (0,005 px por mm).
  vezes = 0;
  while (!(await afastar.isDisabled()) && vezes < 60) {
    await afastar.click();
    vezes++;
    await pagina.waitForTimeout(80);
  }
  await pagina.waitForTimeout(300);
  const longe = await camVista(pagina);
  await afastar.click({ force: true });
  await pagina.waitForTimeout(300);
  const longeDepois = await camVista(pagina);
  confere(
    (await afastar.isDisabled()) && Math.abs(longe.a - 0.005) <= 1e-6 && Math.abs(longeDepois.a - longe.a) <= 1e-9,
    `${rot}: "Afastar" para na escala mínima (0,005 px por mm) e desliga (${vezes} toques, ${longe.a} e ${longeDepois.a})`,
  );

  // Com o painel aberto e 850 digitado, "Aproximar" mantém o painel e o 850 (depois de "Ajustar" há zoom para subir).
  await ajustarBotao.click();
  await esperarVista(pagina, (c) => Math.abs(c.a - inicial.a) <= 0.001 * inicial.a);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  const antesDoPainel = await camVista(pagina);
  await aproximar.click();
  const comPainel = await esperarVista(pagina, (c) => c.a !== antesDoPainel.a);
  confere(Math.abs(comPainel.a / antesDoPainel.a - 1.25) <= 0.00125, `${rot}: com o painel aberto, "Aproximar" multiplica por 1,25 (x ${(comPainel.a / antesDoPainel.a).toFixed(4)})`);
  const painel = await textoDoPainel(pagina);
  confere((await painelDaVista(pagina).count()) === 1 && painel.includes('850'), `${rot}: com 850 digitado, "Aproximar" mantém o painel e o 850`);
}

// --- 3 Mais -----------------------------------------------------------------------------------------------------
const PAINEL_MAIS_BOTOES = ['Desenhar com o dedo', 'Exportar', 'Renomear'];

async function mais(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} Mais`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Mais parede');
  await salaComAbertura(pagina, 'Janela', 0);
  const botao = pagina.getByRole('button', { name: 'Mais', exact: true });

  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 10_000 });
  await pagina.screenshot({ path: join(CAPTURAS, `parede-ipad-3-mais-${largura}x${altura}.png`) });
  confere((await botao.getAttribute('aria-expanded')) === 'true', `${rot}: abre pelo cabeçalho (aria-expanded true)`);
  const faltam = [];
  for (const nome of PAINEL_MAIS_BOTOES) if ((await painelMais(pagina).getByRole('button', { name: nome, exact: true }).count()) !== 1) faltam.push(nome);
  confere(faltam.length === 0, `${rot}: o "Mais" tem "Desenhar com o dedo", "Exportar" e "Renomear" (faltam: ${faltam.join(', ') || 'nenhum'})`);
  const sobram = [];
  for (const nome of ['Ajustar', 'Como desenhar']) if ((await painelMais(pagina).getByRole('button', { name: nome, exact: true }).count()) !== 0) sobram.push(nome);
  confere(sobram.length === 0, `${rot}: o "Mais" não tem "Ajustar" nem "Como desenhar" (tem: ${sobram.join(', ') || 'nenhum'})`);
  const painel = await caixa(painelMais(pagina));
  const cabe = painel.esq >= -0.5 && painel.topo >= -0.5 && painel.dir <= largura + 0.5 && painel.base <= altura + 0.5;
  confere(cabe, `${rot}: o "Mais" cabe na janela (${arred(painel.esq)}, ${arred(painel.topo)} até ${arred(painel.dir)}, ${arred(painel.base)})`);

  // Fecha pelo botão, por Esc e por "Fechar".
  await botao.click();
  await painelMais(pagina).waitFor({ state: 'detached', timeout: 10_000 });
  confere((await botao.getAttribute('aria-expanded')) === 'false', `${rot}: fecha pelo próprio botão`);
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 10_000 });
  await pagina.keyboard.press('Escape');
  await painelMais(pagina).waitFor({ state: 'detached', timeout: 10_000 });
  confere(true, `${rot}: fecha por Esc`);
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 10_000 });
  await painelMais(pagina).getByRole('button', { name: 'Fechar', exact: true }).click();
  await painelMais(pagina).waitFor({ state: 'detached', timeout: 10_000 });
  confere((await botao.getAttribute('aria-expanded')) === 'false', `${rot}: fecha por "Fechar" (aria-expanded false)`);

  // Tocar numa abertura fecha o "Mais" e abre o painel dela.
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 10_000 });
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  confere((await painelMais(pagina).count()) === 0 && (await campoDoPainel(pagina, 'Largura').count()) === 1, `${rot}: tocar numa abertura fecha o "Mais" e abre o painel dela`);

  // Com 850 digitado, "Mais" recusa.
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  await botao.click();
  await pagina.waitForTimeout(400);
  const txt850 = await textoDoPainel(pagina);
  confere(
    (await painelMais(pagina).count()) === 0 && txt850.includes(FRASE_70) && txt850.includes('850'),
    `${rot}: com 850 digitado, "Mais" recusa (a frase no painel, o 850 fica)`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
  await painelSumiu(pagina);

  // Com o "Móvel novo" aberto (contorno riscado), "Mais" recusa e a prévia fica.
  await pagina.getByRole('button', { name: 'Desenhar móvel', exact: true }).click();
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await botao.click();
  await pagina.waitForTimeout(400);
  const novo = painelDaVista(pagina);
  confere(
    (await painelMais(pagina).count()) === 0 &&
      (await novo.locator('.painel-titulo').innerText().catch(() => '')).includes('Móvel novo') &&
      (await novo.getByRole('button', { name: 'Criar', exact: true }).count()) === 1,
    `${rot}: com o "Móvel novo" aberto, "Mais" recusa e a prévia fica`,
  );

  // Com o "Mais" aberto, ir à Planta o fecha (lá e na volta).
  await novo.getByRole('button', { name: 'Cancelar', exact: true }).click();
  await painelSumiu(pagina);
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 10_000 });
  confere((await botao.getAttribute('aria-expanded')) === 'true', `${rot}: o "Mais" está aberto antes de ir à Planta`);
  await aba(pagina, 'Planta').click();
  await pagina.waitForSelector('.palco', { timeout: 30_000 });
  const expandidoNaPlanta = await pagina.getByRole('button', { name: 'Mais', exact: true }).getAttribute('aria-expanded');
  confere((await painelMais(pagina).count()) === 0 && expandidoNaPlanta !== 'true', `${rot}: ir à Planta com o "Mais" aberto o fecha (aria-expanded ${expandidoNaPlanta})`);
  await aba(pagina, 'Croqui').click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 30_000 });
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0 && (await botao.getAttribute('aria-expanded')) !== 'true', `${rot}: de volta à parede, o "Mais" segue fechado`);
}

// --- 4 virar (só 1180 x 820) ------------------------------------------------------------------------------------
async function virar(contexto, erros) {
  const rot = '1180 x 820 virar';
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Virar parede');
  await salaComAbertura(pagina, 'Janela', 0);
  await pagina.getByRole('button', { name: 'Mais', exact: true }).click();
  await painelMais(pagina).waitFor({ timeout: 10_000 });
  await pagina.setViewportSize({ width: 402, height: 874 });
  await pagina.waitForTimeout(600);
  const emPe = painelMais(pagina);
  confere(
    (await emPe.count()) === 1 && (await emPe.getByRole('button', { name: 'Ajustar', exact: true }).count()) === 1,
    `${rot}: com o "Mais" aberto, 402 x 874 mantém o painel e ele ganha "Ajustar"`,
  );
  await pagina.setViewportSize({ width: 1180, height: 820 });
  await pagina.waitForTimeout(600);
  const deitado = painelMais(pagina);
  confere(
    (await deitado.count()) === 1 && (await deitado.getByRole('button', { name: 'Ajustar', exact: true }).count()) === 0,
    `${rot}: de volta a 1180 x 820, o painel continua e não tem "Ajustar"`,
  );
}

// --- 5 dedo -----------------------------------------------------------------------------------------------------
const TEXTO_DEDO = 'Dedo desligado. Ligar';

async function dedo(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} dedo`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dedo parede');
  await salaComAbertura(pagina, 'Janela', 0);
  const svgAntes = await caixa(pagina.locator('svg.vista-da-parede'));
  await botaoDaVista(pagina, 'Desenhar móvel').click();
  await pagina.waitForTimeout(300);
  const aviso = pagina.getByText(TEXTO_DEDO, { exact: true });
  const mostra = (await aviso.count()) === 1 && (await aviso.isVisible());
  confere(mostra, `${rot}: "Desenhar móvel" com o dedo desligado mostra "${TEXTO_DEDO}"`);
  if (mostra) {
    const bAviso = await caixa(aviso);
    const svgDepois = await caixa(pagina.locator('svg.vista-da-parede'));
    confere(bAviso.topo + bAviso.alt / 2 > svgDepois.topo + svgDepois.alt / 2, `${rot}: "${TEXTO_DEDO}" fica embaixo (centro em ${arred(bAviso.topo + bAviso.alt / 2)} px)`);
    confere(
      Math.abs(svgDepois.larg - svgAntes.larg) <= 0.5 && Math.abs(svgDepois.alt - svgAntes.alt) <= 0.5,
      `${rot}: a folha não muda de tamanho (${arred(svgAntes.larg)} x ${arred(svgAntes.alt)} e ${arred(svgDepois.larg)} x ${arred(svgDepois.alt)})`,
    );
    await aviso.click();
    await pagina.waitForTimeout(300);
    confere((await pagina.getByText(TEXTO_DEDO, { exact: true }).count()) === 0, `${rot}: o toque em "${TEXTO_DEDO}" liga o dedo e ele some`);
  }
  await pagina.getByRole('button', { name: 'Parar de desenhar móvel', exact: true }).click();
  await pagina.waitForTimeout(300);
  confere(
    (await vista(pagina).getByRole('button', { name: 'Desenhar móvel', exact: true }).getAttribute('aria-pressed')) === 'false',
    `${rot}: "Parar de desenhar móvel" desliga`,
  );
}

// --- 6 ponto armado ---------------------------------------------------------------------------------------------
async function pontoArmado(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} ponto armado`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Ponto parede');
  await salaComAbertura(pagina, 'Janela', 0);
  const nomes = largura === 1024 ? TIPOS_DA_GRADE : ['Tomada de uso específico'];
  for (const nome of nomes) {
    await botaoDaVista(pagina, 'Marcar ponto').click();
    await pagina.waitForSelector('section.painel-croqui .grade-de-tipos', { timeout: 5_000 });
    await painelDaVista(pagina).getByRole('button', { name: nome, exact: true }).click();
    await painelSumiu(pagina);
    const span = vista(pagina).locator(`button[aria-label="Parar de marcar: ${nome}"] span`);
    if ((await span.count()) !== 1) {
      confere(false, `${rot}: "${nome}" armado (o botão não mostra "${nome} ×")`);
      continue;
    }
    const medida = await span.evaluate((el) => ({
      cabe: el.scrollHeight <= el.clientHeight + 1 && el.scrollWidth <= el.clientWidth + 1,
      fim: el.textContent.trim().endsWith('×'),
      texto: el.textContent.trim(),
    }));
    confere(medida.cabe && medida.fim, `${rot}: "${nome}" cabe inteiro no botão e termina em "×" (${medida.texto}: ${medida.cabe ? 'cabe' : 'não cabe'})`);
    await vista(pagina).locator(`button[aria-label="Parar de marcar: ${nome}"]`).click();
    await pagina.waitForTimeout(200);
  }
}

// --- 7 sair -----------------------------------------------------------------------------------------------------
async function sair(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} sair`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saida-parede');
  await salaComAbertura(pagina, 'Janela', 0);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');

  const listaVisivel = () => pagina.locator('h2:has-text("Projetos neste aparelho")').isVisible().catch(() => false);
  const recusou = async (quando) => {
    const txt = await textoDoPainel(pagina);
    confere(
      (await vista(pagina).count()) === 1 && !(await listaVisivel()) && txt.includes(FRASE_70) && txt.includes('850'),
      `${rot}: ${quando} com 850 recusa (frase e 850 no painel, a vista continua)`,
    );
  };
  await pagina.getByRole('button', { name: 'Projetos', exact: true }).click();
  await pagina.waitForTimeout(400);
  await recusou('"Projetos"');
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForTimeout(400);
  await recusou('"Voltar para a planta"');
  await painelDaVista(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
  await painelSumiu(pagina);

  // Sem número digitado: "Projetos" vai à lista; reabrir o projeto volta à parede de frente.
  await pagina.getByRole('button', { name: 'Projetos', exact: true }).click();
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 10_000 });
  await abrirDaLista(pagina, 'Saida-parede');
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 }).catch(() => {});
  confere((await vista(pagina).count()) === 1, `${rot}: "Projetos" vai à lista e reabrir o projeto volta à parede de frente`);

  // "Voltar para a planta" sem número volta ao croqui.
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 10_000 }).catch(() => {});
  const croqui = (await aba(pagina, 'Croqui').getAttribute('aria-selected')) === 'true';
  confere((await vista(pagina).count()) === 0 && croqui, `${rot}: "Voltar para a planta" volta ao croqui`);
}

// --- 8 Esc com a lista ------------------------------------------------------------------------------------------
async function escComLista(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} Esc com a lista`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Esc parede');
  await salaComAbertura(pagina, 'Janela', 0);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');

  const nome = pagina.locator('button.nome-do-projeto');
  await nome.click();
  await pagina.waitForTimeout(300);
  confere((await nome.getAttribute('aria-expanded')) === 'true', `${rot}: abre a lista pelo nome do projeto`);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  const txt = await textoDoPainel(pagina);
  confere(
    (await nome.getAttribute('aria-expanded')) === 'false' && (await painelDaVista(pagina).count()) === 1 && txt.includes('850'),
    `${rot}: o primeiro Esc fecha só a lista (o painel e o 850 ficam)`,
  );
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), `${rot}: o segundo Esc fecha o painel`);
}

// --- 9 painel e avisos ------------------------------------------------------------------------------------------
async function painelEAvisos(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} painel`;
  const deitado = largura > altura;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Painel parede');
  await salaComAbertura(pagina, 'Janela', 0);
  const folhaAntes = await caixa(pagina.locator('svg.vista-da-parede'));
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await pagina.waitForTimeout(300);
  const folhaDepois = await caixa(pagina.locator('svg.vista-da-parede'));
  const painel = await caixa(painelDaVista(pagina));
  await pagina.screenshot({ path: join(CAPTURAS, `parede-ipad-9-painel-${largura}x${altura}.png`) });
  if (deitado) {
    confere(painel.esq >= folhaDepois.dir - 0.5 && !cruza(painel, folhaDepois), `${rot}: deitado, o painel fica à direita da folha e não a cruza (painel em ${arred(painel.esq)}, folha até ${arred(folhaDepois.dir)})`);
  } else {
    const inteiro = painel.esq >= -0.5 && painel.topo >= -0.5 && painel.dir <= largura + 0.5 && painel.base <= altura + 0.5;
    confere(inteiro, `${rot}: em pé, o painel fica inteiro na janela`);
    const voltar = await caixa(pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }));
    confere(!cruza(painel, voltar), `${rot}: em pé, o painel não cobre "Voltar para a planta"`);
  }
  confere(
    Math.abs(folhaDepois.larg - folhaAntes.larg) <= 0.5 && Math.abs(folhaDepois.alt - folhaAntes.alt) <= 0.5,
    `${rot}: a folha não muda de tamanho ao abrir o painel (${arred(folhaAntes.larg)} x ${arred(folhaAntes.alt)} e ${arred(folhaDepois.larg)} x ${arred(folhaDepois.alt)})`,
  );

  // A faixa de aviso (de largura estimada numa divisória) fica centrada na folha, sem painel.
  const outra = await paginaNova(contexto, erros);
  await novoProjeto(outra, 'Divisoria parede');
  await salaComDivisoria(outra, { divisoria: true });
  await abrirVistaEm(outra, -40, -900);
  await outra.waitForTimeout(300);
  const faixa = outra.locator('.faixas-folha .faixa-folha');
  const textoFaixa = (await faixa.count()) > 0 ? await faixa.first().innerText() : '';
  confere(textoFaixa.includes(AVISO_ESTIMADA), `${rot}: a faixa de aviso aparece na vista da divisória (${textoFaixa.slice(0, 60)})`);
  if (textoFaixa.includes(AVISO_ESTIMADA)) {
    const fb = await caixa(faixa.first());
    const sv = await caixa(outra.locator('svg.vista-da-parede'));
    confere(
      Math.abs((fb.esq + fb.dir) / 2 - (sv.esq + sv.dir) / 2) <= 2,
      `${rot}: a faixa de aviso fica centrada na folha (${arred((fb.esq + fb.dir) / 2)} e ${arred((sv.esq + sv.dir) / 2)})`,
    );
  }
  confere((await painelDaVista(outra).count()) === 0, `${rot}: sem painel, a faixa fica na vista`);
}

// --- 10 outro lado ----------------------------------------------------------------------------------------------
async function outroLado(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} outro lado`;
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Outro lado ipad');
  await salaComDivisoria(pagina, { divisoria: true });
  await abrirVistaEm(pagina, -40, -900);
  await pagina.waitForTimeout(300);
  const botoes = await pagina.locator('section.vista-parede .ferramentas-do-lado button').count();
  confere(botoes === 3, `${rot}: a barra tem 3 botões (${botoes})`);
  conferePlantaPequena(await geometria(pagina), rot);

  const titulo = pagina.locator('.titulo-da-vista');
  const antes = (await titulo.innerText()).trim();
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(400);
  const depois = (await titulo.innerText()).trim();
  confere(antes !== '' && depois !== '' && antes !== depois, `${rot}: "Ver do outro lado" troca o título ("${antes}" para "${depois}")`);
}

// O que toda recusa de saída deixa: a vista e o painel abertos, o 850 e a frase dentro do painel.
async function recusouComO850(pagina, rot, quando) {
  await pagina.waitForTimeout(400);
  const painel = await textoDoPainel(pagina);
  confere(
    (await vista(pagina).count()) === 1 && painel.includes(FRASE_70) && painel.includes('850'),
    `${rot}: ${quando} recusa (a parede e o 850 ficam, e a frase aparece no painel)`,
  );
}

// --- 11 Ir para a planta ----------------------------------------------------------------------------------------
async function irParaAPlanta(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} Ir para a planta`;
  const pagina = await paginaNova(contexto, erros);
  // A sala se desenha na tela do iPad; depois, o tamanho do bloco.
  await pagina.setViewportSize({ width: 1180, height: 820 });
  await novoProjeto(pagina, 'Ir planta');
  await salaComAbertura(pagina, 'Janela', 0);
  await pagina.setViewportSize({ width: largura, height: altura });
  await pagina.waitForTimeout(600);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  // A largura da parede ainda é estimada: "Do canto direito" troca o teclado pelo botão "Ir para a planta".
  await campoDoPainel(pagina, 'Do canto direito').click();
  const ir = painelDaVista(pagina).getByRole('button', { name: 'Ir para a planta', exact: true });
  await ir.waitFor({ timeout: 5_000 });
  await ir.click();
  await recusouComO850(pagina, rot, '"Ir para a planta" com 850 digitado');
  await painelDaVista(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
  await painelSumiu(pagina);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto direito').click();
  await ir.click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 10_000 }).catch(() => {});
  confere((await vista(pagina).count()) === 0, `${rot}: sem número digitado, volta ao croqui`);
}

// --- 13 outro lado com número -----------------------------------------------------------------------------------
async function outroLadoComNumero(contexto, erros, largura, altura) {
  const rot = `${largura} x ${altura} outro lado com número`;
  const pagina = await paginaNova(contexto, erros);
  // A sala se desenha na tela do iPad; depois, o tamanho do bloco.
  await pagina.setViewportSize({ width: 1180, height: 820 });
  await novoProjeto(pagina, 'Outro lado numero');
  await salaComDivisoria(pagina, { divisoria: true });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 0);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -40, -900);
  await pagina.setViewportSize({ width: largura, height: altura });
  await pagina.waitForTimeout(600);
  const titulo = pagina.locator('.titulo-da-vista');
  const antes = (await titulo.innerText()).trim();
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await recusouComO850(pagina, rot, '"Ver do outro lado" com 850 digitado');
  confere((await titulo.innerText()).trim() === antes, `${rot}: a parede é a mesma ("${antes}")`);
}

// --- 12 girar com número ----------------------------------------------------------------------------------------
const GIROS = [[820, 1180], [402, 874], [1180, 820]];

async function girar(contexto, erros) {
  const rot = 'girar';
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Girar parede');
  await salaComAbertura(pagina, 'Janela', 0);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  for (const [width, height] of GIROS) {
    await pagina.setViewportSize({ width, height });
    await pagina.waitForTimeout(600);
    confere((await textoDoPainel(pagina)).includes('850'), `${rot}: em ${width} x ${height}, o painel e o 850 continuam`);
  }
  await pagina.getByRole('button', { name: 'Projetos', exact: true }).click();
  await recusouComO850(pagina, rot, 'depois dos giros, "Projetos"');
  await painelDaVista(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
  await painelSumiu(pagina);

  await pagina.getByRole('button', { name: 'Desenhar móvel', exact: true }).click();
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  for (const [width, height] of GIROS) {
    await pagina.setViewportSize({ width, height });
    await pagina.waitForTimeout(600);
    confere(
      (await textoDoPainel(pagina)).includes('Móvel novo') && (await pagina.locator('svg.vista-da-parede rect.previa-do-movel').count()) === 1,
      `${rot}: em ${width} x ${height}, o "Móvel novo" e a prévia continuam`,
    );
  }
}

// --- Roteiro ----------------------------------------------------------------------------------------------------
const BLOCOS = [
  { nome: '1 disposição', corpo: disposicao },
  { nome: '2 zoom', corpo: zoom },
  { nome: '3 Mais', corpo: mais },
  { nome: '4 virar', tamanhos: [[1180, 820]], corpo: virar },
  { nome: '5 dedo', corpo: dedo },
  { nome: '6 ponto armado', corpo: pontoArmado },
  { nome: '7 sair', corpo: sair },
  { nome: '8 Esc com a lista', corpo: escComLista },
  { nome: '9 painel e avisos', corpo: painelEAvisos },
  { nome: '10 outro lado', tamanhos: [[1180, 820], [1024, 690]], corpo: outroLado },
  { nome: '11 ir para a planta', tamanhos: [[1180, 820], [402, 874]], corpo: irParaAPlanta },
  { nome: '12 girar', tamanhos: [[1180, 820]], corpo: girar },
  { nome: '13 outro lado com número', tamanhos: [[1180, 820], [874, 402]], corpo: outroLadoComNumero },
];

const fila = [];
for (const b of BLOCOS) {
  if (SO && !b.nome.startsWith(SO)) continue;
  for (const [largura, altura] of b.tamanhos ?? TAMANHOS) {
    fila.push({ nome: `${b.nome} ${largura} x ${altura}`, largura, altura, corpo: b.corpo });
  }
}
if (fila.length === 0) falhas.push(`nenhum bloco rodou (AXIORDOS_SO="${SO}")`);

// Uma tarefa: um contexto, uma página, o corpo e a conferência dos erros do console.
async function tarefa({ nome, largura, altura, corpo }) {
  const contexto = await novoContexto(largura, altura);
  const erros = [];
  try {
    await corpo(contexto, erros, largura, altura);
  } catch (erro) {
    confere(false, `${nome}: exceção: ${erro.message.split('\n').filter((l) => l.trim()).slice(0, 3).join(' / ')}`);
  } finally {
    confere(erros.length === 0, `${nome}: sem erro no console (${erros.length ? erros.slice(0, 3).join(' | ') : 'nenhum'})`);
    await contexto.close();
  }
}

await mkdir(CAPTURAS, { recursive: true });
let proximo = 0;
async function trabalhador() {
  while (proximo < fila.length) {
    const t = fila[proximo];
    proximo += 1;
    await tarefa(t);
  }
}
await Promise.all(Array.from({ length: Math.min(PARALELO, fila.length) }, trabalhador));

await navegador.close();
servidor.close();
if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s):`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nparede-ipad.mjs: tudo certo');
