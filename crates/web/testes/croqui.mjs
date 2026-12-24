// Teste de navegador do croqui no iPad (T1, PR 5a): "Novo projeto", a folha com a caneta, o dedo que
// navega, a palma, "Desenhar com o dedo", desfazer e refazer, a recusa, a planta e o 3D, salvar e recuperar,
// duas abas com câmeras próprias, a outra janela (só leitura), a altura da folha e o projeto do desktop.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque, escala 1, como nas capturas) e confere:
//   1. "Novo projeto" cria, abre na aba Croqui e mostra a dica; a folha tem 500 px ou mais de altura;
//   2. um retângulo de 4 x 3 m vira 4 paredes e 1 cômodo (lido na aba Planta, pelo Resumo);
//   3. uma divisória no meio vira 5 paredes e 2 cômodos;
//   4. desfazer e refazer (1 passo e 2 passos), com o nome do passo no botão;
//   5. dedo arrasta e pinça a câmera sem desenhar; com a caneta na folha, a palma não faz nada;
//   6. "Desenhar com o dedo" liga à mão e um dedo desenha uma parede;
//   7. desenhar de novo uma aresta que já existe é recusado com o motivo, e nada muda;
//   8. a planta e o 3D mostram as paredes novas;
//   9. salvar, recarregar e reabrir: continua lá; sem salvar, recarregar oferece recuperar;
//  10. duas abas, cada uma com o seu croqui e a sua câmera;
//  11. outra janela só lê: o aviso de só leitura aparece e nada muda;
//  12. a altura da folha (500 px ou mais);
//  13. o projeto do desktop (obra-com-moveis.axarq): um traço não altera o que já estava (paredes, aberturas
//      e móveis, campo a campo, pelo .axarq exportado); sem nível, a folha passa ao nível criado e não mostra
//      "Sem nível" depois; a câmera não se mexe;
//  14. nenhum erro no console.
// Blocos da 1ª correção (PR 5a, correcoes-pr5a.md):
//  B1. ir do Croqui direto ao 3D (e à Planta) mostra o projeto atual, antes e depois de desfazer;
//  B2. a folha não sai do lugar no meio do traço: recusa seguida de traço que atravessa os 6 s, e
//      uma barra que muda de altura no meio do traço;
//  B3. falha do aparelho e de salvar aparece na folha, fica até o × e não some em 6 s;
//  1.  dois cliques em "Criar" criam um projeto só; "Projeto novo" de novo vira "Projeto-novo-2" com aviso;
//  2-3. contato preso (pointerdown de id ignorado) e palma pela câmera mais antiga (gestos no navegador);
//  4.  "Desenhar com o dedo" ligado aparece pressionado (cor cheia);
//  8.  pointercancel, pinça com dedo que sai, palma, troca de aba no meio do traço, ponto parado na pinça;
//  11. 300 paredes: tempo por traço medido no navegador (a medida sai no log do teste).
// Correção 2 (correcoes2-pr5a.md):
//  N1. desfazer o primeiro traço da obra sem nível volta às 135 formas, e refazer às 148 (bloco da obra);
//  D1. com a palma apoiada, a folha desce pelo que está acima dela: a parede nova sai debaixo da caneta;
//      sem palma, a folha que cresceu não pula ao encostar a caneta; a grade acompanha a folha sem contato;
//  D2. com uma falha na faixa, a recusa de um traço aparece na linha de informação, que some em 6 s; a falha fica;
//  S1. a faixa tem a largura do conteúdo, não a da folha;
//  S2. a dica do projeto vazio diz "caneta ou o dedo" quando "Desenhar com o dedo" está ligado.
// Correção 3 (correcoes3-pr5a.md):
//  1a. palma apoiada, traço de caneta, e traço de dedo com a folha descendo 160 px no meio: as duas paredes saem
//      retas e no lugar; 1b. um dedo navega, a folha muda, o segundo dedo encosta: a câmera não se mexe;
//  2.  sem palma, o pointerdown da caneta não muda o transform de g.camera, e a folha não é remontada.
//

// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/croqui.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta das capturas;
// padrão /tmp). As capturas são feitas com escala 1 (deviceScaleFactor 1).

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
const EXEMPLO = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v22.axarq');
const OBRA = join(AQUI, 'dados', 'obra-com-moveis.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';

const OPCOES_IPAD = {
  viewport: { width: 1180, height: 820 },
  deviceScaleFactor: 1,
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

// As flags do WebGPU por software (as mesmas de `abas.mjs`): a aba 3D precisa de um dispositivo.
const ARGS_WEBGPU = [
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,SkipGpuWatchdog',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--use-angle=vulkan',
];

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

async function esperarRodape(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction(
    (t) => document.querySelector('footer.rodape')?.textContent?.includes(t),
    texto,
    { timeout: limiteMs },
  );
}

async function esperarTexto(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction((t) => document.body.innerText.includes(t), texto, { timeout: limiteMs });
}

async function capturar(pagina, nome) {
  await pagina.screenshot({ path: join(CAPTURAS, nome) }).catch(() => {});
}

// A aba escolhida (Croqui, Planta ou 3D) e o nome do projeto da faixa.
async function clicarAba(pagina, nome) {
  await pagina.locator('nav.abas').getByRole('tab', { name: nome, exact: true }).click();
}

async function abaEscolhida(pagina) {
  return pagina.locator('nav.abas [role=tab][aria-selected=true]').innerText().catch(() => '');
}

// O botão da aba `base` na faixa (o rótulo ganha ", alterações não salvas" quando há alteração pendente).
function botaoDaFaixa(pagina, base) {
  const escapado = base.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return pagina.getByRole('button', { name: new RegExp(`^${escapado}(, alterações não salvas)?$`) });
}

// Abre o projeto `base` na faixa (ou pela lista, se ele não está aberto).
async function irParaProjeto(pagina, base) {
  const nome = botaoDaFaixa(pagina, base);
  if (await nome.isVisible().catch(() => false)) {
    await nome.click();
  } else {
    await pagina.locator('nav.projetos-abertos button.projetos-lista').click();
    await esperarLista(pagina);
    const linha = pagina.locator('article.projeto', { has: pagina.locator(`h3:text-is("${base}")`) });
    await linha.getByRole('button', { name: /^(Abrir|Ir para o projeto)$/ }).click();
  }
}

// A contagem do projeto (paredes e cômodos) pelo Resumo da aba Planta: o Resumo do croqui é só a foto da
// última vez que a Planta foi mostrada, então a conta passa pela Planta e volta ao croqui.
async function contagem(pagina) {
  const atual = await abaEscolhida(pagina);
  await clicarAba(pagina, 'Planta');
  await pagina.waitForSelector('.resumo .linha', { state: 'attached' });
  const linhas = await pagina.$$eval('.resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  const resumo = Object.fromEntries(linhas);
  if (atual.includes('Croqui')) await clicarAba(pagina, 'Croqui');
  return { paredes: Number(resumo.Paredes), comodos: Number(resumo['Cômodos']) };
}

// Transformação da câmera: escala (a) e deslocamento (e, f) do grupo da câmera, e onde a folha está na tela.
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

// Converte milímetros do mundo (Y para cima) em pontos da tela, com a câmera atual.
function naTela(cam, x, y) {
  return [cam.esquerda + cam.a * x + cam.e, cam.topo + cam.d * -y + cam.f];
}

// Um traço de ponteiro (caneta, dedo ou mouse) na folha, pelos pontos do mundo (mm), com tremor de semente
// fixa (até 1,5 px), uma interpolação de 6 passos por trecho, e os eventos de `pointer*` disparados na folha.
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

// Dispara eventos de ponteiro na folha, em ordem (`pointerdown`, `pointermove`, `pointerup`, `pointercancel`).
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

// Um traço do dedo ou da caneta em pixels (sem o mundo), para os testes de câmera.
function arrastePx(id, tipo, de, ate, passos = 4) {
  const eventos = [{ t: 'pointerdown', id, tipo, x: de[0], y: de[1] }];
  for (let i = 1; i <= passos; i++) {
    const t = i / passos;
    eventos.push({ t: 'pointermove', id, tipo, x: de[0] + (ate[0] - de[0]) * t, y: de[1] + (ate[1] - de[1]) * t });
  }
  return eventos;
}

// Ponto do meio da folha, em pixels da página.
async function meioDaFolha(pagina) {
  const cam = await camera(pagina);
  return [cam.esquerda + cam.largura / 2, cam.topo + cam.altura / 2];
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
const DENTRO_DA_SALA = [
  [-1000, -500],
  [-1000, 0],
];

async function ajustar(pagina) {
  await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
}

// Um espaçador acima da folha (na mesma seção): a folha desce `px` pixels, como quando algo acima dela cresce.
// Espera um pouco para o observador da folha medir de novo.
async function crescerAcimaDaFolha(pagina, px) {
  await pagina.evaluate((altura) => {
    let espaco = document.querySelector('div.teste-espacador');
    if (!espaco) {
      espaco = document.createElement('div');
      espaco.className = 'teste-espacador';
      document.querySelector('.folha-caixa').before(espaco);
    }
    espaco.style.height = `${altura}px`;
  }, px);
  await pagina.waitForTimeout(150);
}

async function removerEspacador(pagina) {
  await pagina.evaluate(() => document.querySelector('div.teste-espacador')?.remove());
}

const PASTA_TEMP = await mkdtemp(join(tmpdir(), 'croqui-'));

// Lê as entradas de um zip (o .axarq) pelo diretório central, sem dependências (STORED ou DEFLATE).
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

// O projeto como o arquivo o guarda: vai à Planta (onde fica "Exportar"), baixa o .axarq e lê o projeto.json.
// Volta à aba de onde saiu.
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

// Milímetros do mundo para pixels da página, com a câmera que `camera` devolve (a inversa de `naTela`).
function noMundo(cam, px, py) {
  return { x: (px - cam.esquerda - cam.e) / cam.a, y: -(py - cam.topo - cam.f) / cam.d };
}

// Duas câmeras são a mesma (escala e deslocamento).
function mesmaCamera(a, b) {
  return Math.abs(a.a - b.a) < 1e-9 && Math.abs(a.e - b.e) < 1e-9 && Math.abs(a.f - b.f) < 1e-9;
}

// O texto do aviso da folha (a faixa), ou `null` se ela não está na tela.
async function avisoDaFolha(pagina) {
  const faixa = pagina.locator('.faixa-folha');
  return (await faixa.count()) > 0 ? faixa.first().innerText() : null;
}

// Paredes do projeto exportado, pelo id, e as que não existiam antes.
function paredesNovas(antes, depois) {
  return Object.keys(depois.paredes).filter((id) => !(id in antes.paredes));
}

// Os pontos de um traço, em mm, como os eventos do navegador (um a cada ponto, para o caminho mais curto).
function pontosDoTraco(cam, pontosMm) {
  const saida = [];
  for (let i = 0; i < pontosMm.length - 1; i++) {
    const [x0, y0] = pontosMm[i];
    const [x1, y1] = pontosMm[i + 1];
    for (let k = 0; k < 6; k++) {
      const t = k / 6;
      saida.push(naTela(cam, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t));
    }
  }
  const ultimo = pontosMm.at(-1);
  saida.push(naTela(cam, ultimo[0], ultimo[1]));
  return saida;
}

// Quantas paredes a cena 3D guardou (o atributo do canvas), ou `null` se a aba 3D não tem o canvas.
async function paredesDaCena3d(pagina) {
  await pagina.waitForTimeout(300);
  const valor = await pagina.getAttribute('canvas.tela3d', 'data-paredes').catch(() => null);
  return valor === null ? null : Number(valor);
}

// O atributo de um canvas 3D: a revisão do projeto que a cena montou.
async function revisaoDaCena3d(pagina) {
  const valor = await pagina.getAttribute('canvas.tela3d', 'data-revisao').catch(() => null);
  return valor === null ? null : Number(valor);
}

// "Novo projeto" (com o nome dado, ou o padrão), "Criar", e espera a folha.
async function novoProjeto(pagina, nome) {
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  if (nome) await pagina.locator('section.novo-projeto input.campo').fill(nome);
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
}

const EXEMPLO_BYTES = await readFile(EXEMPLO);
const OBRA_BYTES = await readFile(OBRA);

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });
const errosGerais = [];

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

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarLista(pagina);
  return pagina;
}

// Bloco principal: um projeto novo, desenhado do começo ao fim.
await bloco('croqui', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);

  // 1. Novo projeto: a pergunta do nome, "Criar", e o projeto abre no Croqui com a dica.
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  confere((await pagina.locator('section.novo-projeto input.campo').inputValue()) === 'Projeto novo', 'a pergunta do nome vem com "Projeto novo"');
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  confere((await abaEscolhida(pagina)).includes('Croqui'), 'o projeto novo abre na aba Croqui');
  confere(await botaoDaFaixa(pagina, 'Projeto-novo').isVisible(), 'o projeto novo aparece na faixa como "Projeto-novo"');
  await pagina.waitForSelector('p.dica-folha', { timeout: 20_000 });
  // A dica é a da caneta, ou a da caneta e do dedo quando "Desenhar com o dedo" está ligado (ver S2, abaixo).
  confere(/^Desenhe as paredes com a caneta( ou o dedo)?\. Elas saem retas\.$/.test((await pagina.innerText('p.dica-folha')).trim()), 'a dica do projeto vazio aparece na folha');
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await capturar(pagina, 'croqui-vazio.png');

  // 12. Altura da folha (500 px ou mais no iPad 1180 x 820).
  const alturaFolha = (await camera(pagina)).altura;
  confere(alturaFolha >= 500, `a folha tem ${Math.round(alturaFolha)} px de altura (500 ou mais)`);

  // 2. Retângulo de 4 x 3 m: 4 paredes e 1 cômodo.
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await pagina.waitForFunction(() => !document.querySelector('p.dica-folha'), null, { timeout: 10_000 });
  let c = await contagem(pagina);
  confere(c.paredes === 4 && c.comodos === 1, `o retângulo vira 4 paredes e 1 cômodo (${c.paredes} e ${c.comodos})`);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await capturar(pagina, 'croqui-retangulo.png');

  // 3. Divisória no meio: 5 paredes e 2 cômodos.
  await tracar(pagina, DIVISORIA);
  c = await contagem(pagina);
  confere(c.paredes === 5 && c.comodos === 2, `a divisória vira 5 paredes e 2 cômodos (${c.paredes} e ${c.comodos})`);

  // 4. Desfazer e refazer: um passo (a divisória), depois dois (o retângulo também).
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  c = await contagem(pagina);
  confere(c.paredes === 4 && c.comodos === 1, `desfazer tira a divisória (${c.paredes} e ${c.comodos})`);
  const nomeRefazer = await pagina.getByRole('button', { name: /^Refazer/ }).getAttribute('aria-label');
  confere(nomeRefazer?.startsWith('Refazer') && nomeRefazer.length > 'Refazer'.length, `o refazer diz o passo ("${nomeRefazer}")`);
  await pagina.getByRole('button', { name: /^Refazer/ }).click();
  c = await contagem(pagina);
  confere(c.paredes === 5 && c.comodos === 2, `refazer põe a divisória de volta (${c.paredes} e ${c.comodos})`);
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  c = await contagem(pagina);
  confere(c.paredes === 0 && c.comodos === 0, `dois desfazeres voltam ao projeto vazio (${c.paredes} e ${c.comodos})`);
  confere(await pagina.getByRole('button', { name: /^Desfazer/ }).isDisabled(), 'sem passo para desfazer, o botão fica desligado');
  await pagina.getByRole('button', { name: /^Refazer/ }).click();
  await pagina.getByRole('button', { name: /^Refazer/ }).click();
  c = await contagem(pagina);
  confere(c.paredes === 5 && c.comodos === 2, `dois refazeres trazem tudo de volta (${c.paredes} e ${c.comodos})`);
  await esperarRodape(pagina, 'Guardado só neste iPad');

  // 5. Dedo navega e não desenha; dois dedos pinçam; a palma com a caneta não faz nada.
  await ajustar(pagina);
  await pagina.waitForTimeout(100);
  const antesDoDedo = await camera(pagina);
  const meio = await meioDaFolha(pagina);
  await enviar(pagina, arrastePx(1, 'touch', meio, [meio[0] + 80, meio[1] - 30]));
  await enviar(pagina, [{ t: 'pointerup', id: 1, tipo: 'touch', x: meio[0] + 80, y: meio[1] - 30 }]);
  const depoisDoArrasto = await camera(pagina);
  confere(depoisDoArrasto.e !== antesDoDedo.e || depoisDoArrasto.f !== antesDoDedo.f, 'um dedo arrasta a câmera');
  c = await contagem(pagina);
  confere(c.paredes === 5, `o dedo não desenhou nada (${c.paredes} paredes)`);
  await ajustar(pagina);
  const antesDoPinca = await camera(pagina);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: meio[0] - 50, y: meio[1] },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: meio[0] + 50, y: meio[1] },
    { t: 'pointermove', id: 2, tipo: 'touch', x: meio[0] + 110, y: meio[1] },
    { t: 'pointermove', id: 2, tipo: 'touch', x: meio[0] + 150, y: meio[1] },
    { t: 'pointerup', id: 1, tipo: 'touch', x: meio[0] - 50, y: meio[1] },
    { t: 'pointerup', id: 2, tipo: 'touch', x: meio[0] + 150, y: meio[1] },
  ]);
  const depoisDoPinca = await camera(pagina);
  confere(depoisDoPinca.a > antesDoPinca.a * 1.5, `dois dedos pinçam (escala ${antesDoPinca.a.toFixed(4)} -> ${depoisDoPinca.a.toFixed(4)})`);
  c = await contagem(pagina);
  confere(c.paredes === 5, `o pinça não desenhou nada (${c.paredes} paredes)`);

  // Palma: a caneta chega com a folha em outra posição; o dedo que mexe depois não move a câmera.
  await ajustar(pagina);
  const antesDaPalma = await camera(pagina);
  await enviar(pagina, [{ t: 'pointerdown', id: 9, tipo: 'pen', x: meio[0] - 200, y: meio[1] - 150 }]);
  await enviar(pagina, arrastePx(2, 'touch', meio, [meio[0] + 120, meio[1] + 60]));
  const comPalma = await camera(pagina);
  confere(comPalma.e === antesDaPalma.e && comPalma.f === antesDaPalma.f, 'com a caneta na folha, o dedo (a palma) não mexe na câmera');
  await enviar(pagina, [{ t: 'pointerup', id: 9, tipo: 'pen', x: meio[0] - 200, y: meio[1] - 150 }]);
  c = await contagem(pagina);
  confere(c.paredes === 5, `a caneta de toque curto e a palma não criaram paredes (${c.paredes})`);
  confere((await pagina.getAttribute('button[aria-pressed]', 'aria-pressed')) === 'false', '"Desenhar com o dedo" desligou quando a caneta chegou');

  // 6. "Desenhar com o dedo" ligado à mão: um dedo desenha uma parede dentro da sala da esquerda.
  await ajustar(pagina);
  await pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true }).click();
  confere((await pagina.getAttribute('button[aria-pressed]', 'aria-pressed')) === 'true', 'ligado à mão, "Desenhar com o dedo" aparece pressionado');
  // Item 4: ligado, o botão tem fundo cheio (como a aba ativa); desligado, não tem.
  const fundoLigado = await pagina.$eval('button[aria-pressed]', (b) => getComputedStyle(b).backgroundColor);
  confere(fundoLigado === 'rgb(21, 67, 77)', `"Desenhar com o dedo" ligado tem fundo cheio (${fundoLigado})`);
  await tracar(pagina, DENTRO_DA_SALA, { tipo: 'touch', id: 3 });
  c = await contagem(pagina);
  confere(c.paredes === 6, `um dedo com o botão ligado desenha uma parede (${c.paredes})`);
  await capturar(pagina, 'croqui-dedo.png');
  await pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true }).click();
  confere((await pagina.getAttribute('button[aria-pressed]', 'aria-pressed')) === 'false', 'desligado à mão, o dedo volta a navegar');
  const fundoDesligado = await pagina.$eval('button[aria-pressed]', (b) => getComputedStyle(b).backgroundColor);
  confere(fundoDesligado !== 'rgb(21, 67, 77)', `desligado, o botão não tem o fundo cheio (${fundoDesligado})`);

  // 7. Recusa: a mesma aresta de cima de novo. Aparece o motivo e nada muda.
  await ajustar(pagina);
  await tracar(pagina, [
    [-2000, 1500],
    [2000, 1500],
  ]);
  await pagina.waitForSelector('.faixa-folha', { timeout: 10_000 });
  const motivo = await pagina.innerText('.faixa-folha');
  confere(motivo.includes('Esse traço já existe como parede: nada a criar.'), `a recusa diz o motivo ("${motivo}")`);
  confere((await pagina.getAttribute('.faixa-folha', 'role')) === 'status', 'o motivo tem papel de status');
  c = await contagem(pagina);
  confere(c.paredes === 6, `a recusa não mexeu no projeto (${c.paredes} paredes)`);
  await capturar(pagina, 'croqui-recusa.png');

  // 8. Planta e 3D mostram as paredes novas.
  await clicarAba(pagina, 'Planta');
  await pagina.waitForSelector('img.planta-img', { timeout: 20_000 });
  confere(Number(await pagina.getAttribute('img.planta-img', 'data-formas')) > 0, 'a planta mostra as paredes novas');
  await capturar(pagina, 'croqui-planta.png');
  await clicarAba(pagina, '3D');
  await pagina.waitForFunction(() => !!document.querySelector('.resumo'), null, { timeout: 20_000 });
  c = await contagem(pagina);
  confere(c.paredes === 6, `o 3D e o Resumo veem as 6 paredes (${c.paredes})`);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');

  // 9. Salvar, recarregar e reabrir: continua. Sem salvar, recarregar oferece recuperar.
  await pagina.getByRole('button', { name: /^Salvar/ }).click();
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await pagina.getByRole('button', { name: 'Abrir', exact: true }).first().click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  c = await contagem(pagina);
  confere(c.paredes === 6 && c.comodos === 2, `depois de salvar e reabrir, as 6 paredes e os 2 cômodos continuam (${c.paredes} e ${c.comodos})`);

  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await tracar(pagina, [
    [-1000, 500],
    [-1000, 1000],
  ]);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await pagina.waitForTimeout(300);
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await pagina.getByRole('button', { name: 'Abrir', exact: true }).first().click();
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  confere((await pagina.innerText('section.recuperacao h2')).includes('1 alteração não salva'), 'sem salvar, recarregar oferece a recuperação do traço');
  await pagina.getByRole('button', { name: 'Recuperar', exact: true }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  c = await contagem(pagina);
  confere(c.paredes === 7, `recuperar traz o traço de volta (${c.paredes} paredes)`);

  // 10. Duas abas: cada uma com o seu croqui e a sua câmera.
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  const camaraPrimeiro = await camera(pagina);
  await pagina.locator('nav.projetos-abertos button.projetos-lista').click();
  await esperarLista(pagina);
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  await pagina.locator('section.novo-projeto input.campo').fill('Segundo');
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  await tracar(pagina, [
    [0, 0],
    [1500, 0],
  ], { tipo: 'pen', id: 4 });
  c = await contagem(pagina);
  confere(c.paredes === 1, `o projeto Segundo tem a sua parede (${c.paredes})`);
  const meioSegundo = await meioDaFolha(pagina);
  await enviar(pagina, arrastePx(5, 'touch', meioSegundo, [meioSegundo[0] + 150, meioSegundo[1]]));
  await enviar(pagina, [{ t: 'pointerup', id: 5, tipo: 'touch', x: meioSegundo[0] + 150, y: meioSegundo[1] }]);
  const camaraSegundo = await camera(pagina);
  confere(camaraSegundo.e !== camaraPrimeiro.e || camaraSegundo.f !== camaraPrimeiro.f, 'o Segundo foi arrastado (câmera própria)');

  await irParaProjeto(pagina, 'Projeto-novo');
  await pagina.waitForSelector('svg.folha');
  c = await contagem(pagina);
  confere(c.paredes === 7, `a aba Projeto-novo continua com as 7 paredes dela (${c.paredes})`);
  const voltouPrimeiro = await camera(pagina);
  confere(voltouPrimeiro.e === camaraPrimeiro.e && voltouPrimeiro.f === camaraPrimeiro.f && voltouPrimeiro.a === camaraPrimeiro.a, 'ao voltar, a câmera do Projeto-novo é a mesma');
  await capturar(pagina, 'croqui-duas-abas.png');
  await irParaProjeto(pagina, 'Segundo');
  await pagina.waitForSelector('svg.folha');
  const voltouSegundo = await camera(pagina);
  confere(voltouSegundo.e === camaraSegundo.e && voltouSegundo.f === camaraSegundo.f, 'ao voltar, a câmera do Segundo também é a sua');

  // 11. Outra janela deste iPad: a mesma base, só leitura. Desenhar mostra o aviso e nada muda.
  // Com alteração não salva numa janela, a outra não abre o projeto (recusa, PR 1): salva antes.
  await irParaProjeto(pagina, 'Projeto-novo');
  await pagina.getByRole('button', { name: /^Salvar/ }).click();
  await esperarRodape(pagina, 'Guardado só neste iPad');
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("Projeto-novo")') })
    .getByRole('button', { name: /^Abrir$/ })
    .click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await outra.waitForSelector('svg.folha');
  await tracar(outra, DENTRO_DA_SALA, { tipo: 'pen', id: 6 });
  await outra.waitForSelector('.faixa-folha', { timeout: 10_000 });
  confere((await outra.innerText('.faixa-folha')).includes('Aberto em outra janela deste iPad: só leitura.'), 'a outra janela, desenhando, vê o aviso de só leitura');
  c = await contagem(outra);
  confere(c.paredes === 7, `a outra janela não mudou o projeto (${c.paredes} paredes)`);
  await capturar(outra, 'croqui-so-leitura.png');
  await outra.close();
});

// 13. O projeto do desktop: um traço não altera o que já estava (contagem antes e depois).
await bloco('obra do desktop', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', OBRA_BYTES)]);
  await esperarTexto(pagina, 'guardado neste iPad', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') })
    .getByRole('button', { name: /^Abrir/ })
    .click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  const antes = await contagem(pagina);
  const projetoAntes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  const cam = await camera(pagina);
  // A planta da folha é desenhada depois da montagem: espera ela aparecer antes de contar.
  await pagina.waitForSelector('image.planta-croqui', { timeout: 10_000 }).catch(() => {});
  const formasAntes = Number(await pagina.getAttribute('image.planta-croqui', 'data-formas').catch(() => 0));
  // Um traço curto no canto superior esquerdo da folha, em pixels: quase sempre longe das paredes da obra.
  const [x, y] = [cam.esquerda + 60, cam.topo + 60];
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'pen', x, y },
    { t: 'pointermove', id: 1, tipo: 'pen', x: x + 80, y },
    { t: 'pointermove', id: 1, tipo: 'pen', x: x + 80, y: y + 60 },
    { t: 'pointerup', id: 1, tipo: 'pen', x: x + 80, y: y + 60 },
  ]);
  const depois = await contagem(pagina);
  confere(depois.paredes >= antes.paredes && depois.paredes <= antes.paredes + 2, `o traço na obra criou paredes sem apagar as antigas (${antes.paredes} -> ${depois.paredes})`);
  confere(depois.comodos >= antes.comodos, `os cômodos da obra continuam (${antes.comodos} -> ${depois.comodos})`);

  // 5. A obra não tem nível: depois do primeiro traço, a folha passa ao Térreo criado (a planta mostra as
  // paredes antigas e a nova) e "Sem nível" não aparece mais. A câmera não se mexe com o traço.
  confere(mesmaCamera(cam, await camera(pagina)), 'o primeiro traço da obra não mexe na câmera');
  const opcoes = await pagina.$$eval('.croqui-barra select option', (os) => os.map((o) => o.textContent.trim()));
  const niveis = opcoes.filter((texto) => Number.isNaN(Number(texto)));
  confere(!niveis.includes('Sem nível'), `depois do primeiro traço, a obra não mostra "Sem nível" (níveis: ${JSON.stringify(niveis)})`);
  // A planta refeita chega no quadro seguinte ao traço: espera até 5 s pelo número maior.
  const limite = Date.now() + 5_000;
  let formasDepois = 0;
  while (Date.now() < limite) {
    formasDepois = Number(await pagina.getAttribute('image.planta-croqui', 'data-formas').catch(() => 0));
    if (formasDepois > formasAntes) break;
    await pagina.waitForTimeout(100);
  }
  confere(formasDepois > formasAntes, `a planta da folha inclui as paredes antigas e a nova (formas ${formasAntes} -> ${formasDepois})`);

  // 7. Paredes, aberturas e móveis antigos: campo a campo, pelo .axarq exportado (não só a contagem).
  const projetoDepois = await exportarProjeto(pagina);
  for (const tabela of ['paredes', 'aberturas', 'moveis']) {
    const ids = Object.keys(projetoAntes[tabela]);
    const sumidos = ids.filter((id) => !(id in projetoDepois[tabela]));
    const mudados = ids.filter((id) => !isDeepStrictEqual(projetoAntes[tabela][id], projetoDepois[tabela][id]));
    confere(
      sumidos.length === 0 && mudados.length === 0,
      `${tabela} antigos iguais campo a campo (${ids.length} antes; ${mudados.length} mudaram; ${sumidos.length} sumiram)`,
    );
  }
  confere(paredesNovas(projetoAntes, projetoDepois).length >= 1, `o traço criou ${paredesNovas(projetoAntes, projetoDepois).length} parede(s) nova(s) no arquivo`);
  // N1 (correção 2): desfazer o primeiro traço da obra (sem nível) volta à planta de antes, e refazer põe o
  // traço de volta. Antes, a folha ficava vazia: o nível escolhido pelo traço já não existia depois de desfazer.
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  const formasDesfeito = await esperarFormas(pagina, (f) => f === formasAntes, 5_000);
  confere(formasDesfeito === formasAntes, `desfazer o primeiro traço da obra volta às ${formasAntes} formas (${formasDesfeito})`);
  await pagina.getByRole('button', { name: /^Refazer/ }).click();
  const formasRefeito = await esperarFormas(pagina, (f) => f === formasDepois, 5_000);
  confere(formasRefeito === formasDepois, `refazer o primeiro traço da obra volta às ${formasDepois} formas (${formasRefeito})`);
  await capturar(pagina, 'croqui-obra.png');
});

// Falha provocada no aparelho (o worker recusa a próxima operação), como em abas.mjs.
async function testeDoWorker(pagina, flags) {
  await pagina.evaluate((f) => window.__workers.at(-1).postMessage({ tipo: 'teste', ...f }), flags);
}

const perto = (p, q, tolerancia = 30) => Math.hypot(p.x - q.x, p.y - q.y) <= tolerancia;

// B1: do Croqui direto ao 3D e à Planta (sem passar pela Planta antes), antes e depois de desfazer.
await bloco('3D direto do croqui', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await pagina.waitForFunction(() => !document.querySelector('p.dica-folha'), null, { timeout: 10_000 });
  await clicarAba(pagina, '3D');
  const revisaoAntes = await revisaoDaCena3d(pagina);
  let n = await paredesDaCena3d(pagina);
  confere(n === 4, `do croqui direto ao 3D, a cena tem as 4 paredes do retângulo (${n})`);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  await clicarAba(pagina, '3D');
  n = await paredesDaCena3d(pagina);
  const revisaoDepois = await revisaoDaCena3d(pagina);
  confere(n === 0, `depois de desfazer, o 3D direto do croqui mostra 0 paredes (${n})`);
  confere(revisaoDepois !== null && revisaoAntes !== null && revisaoDepois > revisaoAntes, `a cena do 3D é da revisão nova (${revisaoAntes} -> ${revisaoDepois})`);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await pagina.getByRole('button', { name: /^Refazer/ }).click();
  await clicarAba(pagina, 'Planta');
  await pagina.waitForSelector('img.planta-img', { timeout: 20_000 }).catch(() => {});
  const formas = Number(await pagina.getAttribute('img.planta-img', 'data-formas').catch(() => 0));
  confere(formas > 0, `do croqui direto à Planta, a planta mostra as paredes refeitas (formas ${formas})`);
  await clicarAba(pagina, '3D');
  n = await paredesDaCena3d(pagina);
  confere(n === 4, `depois de refazer, o 3D direto mostra as 4 paredes de volta (${n})`);
  await capturar(pagina, 'croqui-3d-direto.png');
});

// B2: a folha não se mexe no meio do traço. Um traço que atravessa os 6 s do aviso da recusa, e uma barra
// que cresce no meio do traço: em ambos, a parede sai reta e no lugar.
await bloco('a folha não se mexe no traço', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await pagina.waitForFunction(() => !document.querySelector('p.dica-folha'), null, { timeout: 10_000 });
  const antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  // A recusa: a mesma aresta de cima. O aviso aparece na folha, por 6 s.
  const recusouEm = Date.now();
  await tracar(pagina, [
    [-2000, 1500],
    [2000, 1500],
  ]);
  await pagina.waitForSelector('.faixa-folha', { timeout: 10_000 });
  // Um traço começado antes dos 6 s e terminado depois.
  const cam = await camera(pagina);
  const pts = pontosDoTraco(cam, [
    [-1000, 800],
    [1000, 800],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'pen', x: pts[0][0], y: pts[0][1] },
    ...pts.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 1, tipo: 'pen', x, y })),
  ]);
  const faltam = 6_500 - (Date.now() - recusouEm);
  if (faltam > 0) await pagina.waitForTimeout(faltam);
  confere(Date.now() - recusouEm > 6_000, 'o traço atravessou os 6 s do aviso da recusa');
  await enviar(pagina, [
    ...pts.slice(4).map(([x, y]) => ({ t: 'pointermove', id: 1, tipo: 'pen', x, y })),
    { t: 'pointerup', id: 1, tipo: 'pen', x: pts.at(-1)[0], y: pts.at(-1)[1] },
  ]);
  const depois = await exportarProjeto(pagina);
  const novas = paredesNovas(antes, depois);
  confere(novas.length === 1, `a recusa não criou nada, e o traço atravessando os 6 s criou 1 parede (${novas.length})`);
  const p = novas.length === 1 ? depois.paredes[novas[0]] : null;
  const reta = p && perto(p.inicio, { x: -1000, y: 800 }) && perto(p.fim, { x: 1000, y: 800 });
  const invertida = p && perto(p.inicio, { x: 1000, y: 800 }) && perto(p.fim, { x: -1000, y: 800 });
  confere(Boolean(reta || invertida), `a parede atravessando os 6 s sai reta e no lugar (${p ? JSON.stringify([p.inicio, p.fim]) : 'sem parede'})`);

  // Uma barra que cresce 160 px no meio do traço: a folha continua onde estava quando a pessoa encostou.
  const antesDaAltura = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  const cam2 = await camera(pagina);
  const pts2 = pontosDoTraco(cam2, [
    [-1000, -900],
    [1000, -900],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 2, tipo: 'pen', x: pts2[0][0], y: pts2[0][1] },
    ...pts2.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 2, tipo: 'pen', x, y })),
  ]);
  await pagina.$eval('.croqui-barra', (barra) => {
    barra.style.minHeight = '160px';
  });
  await enviar(pagina, [
    ...pts2.slice(4).map(([x, y]) => ({ t: 'pointermove', id: 2, tipo: 'pen', x, y })),
    { t: 'pointerup', id: 2, tipo: 'pen', x: pts2.at(-1)[0], y: pts2.at(-1)[1] },
  ]);
  await pagina.$eval('.croqui-barra', (barra) => {
    barra.style.minHeight = '';
  });
  const depoisDaAltura = await exportarProjeto(pagina);
  const novas2 = paredesNovas(antesDaAltura, depoisDaAltura);
  const p2 = novas2.length === 1 ? depoisDaAltura.paredes[novas2[0]] : null;
  const certa = p2 && ((perto(p2.inicio, { x: -1000, y: -900 }) && perto(p2.fim, { x: 1000, y: -900 })) || (perto(p2.inicio, { x: 1000, y: -900 }) && perto(p2.fim, { x: -1000, y: -900 })));
  confere(Boolean(certa), `a barra que cresce no meio do traço não move a parede (${p2 ? JSON.stringify([p2.inicio, p2.fim]) : `${novas2.length} paredes novas`})`);
  await capturar(pagina, 'croqui-folha-estavel.png');
});

// B3: falha do aparelho e falha de salvar aparecem na folha, ficam até o × e não somem em 6 s.
await bloco('falhas no croqui', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  // A próxima operação do aparelho quebra; a falha chega depois, e a folha a mostra.
  await testeDoWorker(pagina, { falharProxima: 1 });
  await tracar(pagina, DIVISORIA);
  await pagina.waitForFunction(() => !!document.querySelector('.faixa-folha'), null, { timeout: 15_000 }).catch(() => {});
  let aviso = await avisoDaFolha(pagina);
  confere(aviso !== null && aviso.includes('Não foi possível guardar'), `a falha do aparelho aparece na folha ("${aviso}")`);
  confere(await pagina.getByRole('button', { name: 'Fechar aviso', exact: true }).isVisible().catch(() => false), 'a falha tem um × para fechar');
  await capturar(pagina, 'croqui-falha-aberta.png');
  await pagina.waitForTimeout(6_500);
  aviso = await avisoDaFolha(pagina);
  confere(aviso !== null && aviso.includes('Não foi possível guardar'), 'a falha não some em 6 s');
  // Começar um traço não a limpa.
  const cam = await camera(pagina);
  const [x, y] = [cam.esquerda + 200, cam.topo + 200];
  await enviar(pagina, [
    { t: 'pointerdown', id: 2, tipo: 'pen', x, y },
    { t: 'pointermove', id: 2, tipo: 'pen', x: x + 30, y: y + 30 },
  ]);
  aviso = await avisoDaFolha(pagina);
  confere(aviso !== null && aviso.includes('Não foi possível guardar'), 'começar um traço não limpa a falha');
  await enviar(pagina, [{ t: 'pointerup', id: 2, tipo: 'pen', x: x + 30, y: y + 30 }]);
  await pagina.getByRole('button', { name: 'Fechar aviso', exact: true }).click();
  confere((await avisoDaFolha(pagina)) === null, 'o × fecha a falha');
  // Falha de salvar: com o aparelho parado, salvar recusa e a folha diz por quê.
  await pagina.getByRole('button', { name: /^Salvar/ }).click();
  aviso = await avisoDaFolha(pagina);
  confere(aviso !== null && aviso.includes('Não foi possível salvar'), `salvar que falha aparece na folha ("${aviso}")`);
  await pagina.waitForTimeout(6_500);
  aviso = await avisoDaFolha(pagina);
  confere(aviso !== null && aviso.includes('Não foi possível salvar'), 'a falha de salvar não some em 6 s');
  await pagina.getByRole('button', { name: 'Fechar aviso', exact: true }).click();
  confere((await avisoDaFolha(pagina)) === null, 'o × fecha a falha de salvar');
  // Fechada, a falha do aparelho não volta ao trocar de aba.
  await clicarAba(pagina, 'Planta');
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  confere((await avisoDaFolha(pagina)) === null, 'a falha fechada não volta ao trocar de aba');
  await capturar(pagina, 'croqui-falha.png');
});

// Correções 2, 3 e 8 no navegador: cancelar no meio do traço, pinça com dedo que sai, palma, troca de aba
// no meio do traço e o ponto sob os dedos.
await bloco('gestos da folha', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await pagina.waitForFunction(() => !document.querySelector('p.dica-folha'), null, { timeout: 10_000 });

  // pointercancel no meio do traço: nada é criado, e o soltar depois não cria nada.
  let antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  let cam = await camera(pagina);
  let pts = pontosDoTraco(cam, [
    [-1500, -1000],
    [-500, -1000],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'pen', x: pts[0][0], y: pts[0][1] },
    ...pts.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 1, tipo: 'pen', x, y })),
    { t: 'pointercancel', id: 1, tipo: 'pen', x: pts[3][0], y: pts[3][1] },
    { t: 'pointerup', id: 1, tipo: 'pen', x: pts.at(-1)[0], y: pts.at(-1)[1] },
  ]);
  let depois = await exportarProjeto(pagina);
  confere(paredesNovas(antes, depois).length === 0, 'pointercancel no meio do traço não cria nada');

  // Pinça com um dedo que sai: sem salto, e o dedo que fica continua a navegar.
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  const m = await meioDaFolha(pagina);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: m[0] - 60, y: m[1] },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: m[0] + 60, y: m[1] },
    { t: 'pointermove', id: 2, tipo: 'touch', x: m[0] + 120, y: m[1] + 20 },
  ]);
  const antesDeSoltar = await camera(pagina);
  await enviar(pagina, [{ t: 'pointerup', id: 1, tipo: 'touch', x: m[0] - 60, y: m[1] }]);
  const aoSoltar = await camera(pagina);
  confere(mesmaCamera(antesDeSoltar, aoSoltar), 'um dedo sai da pinça e a câmera não dá salto');
  const origem = naTela(aoSoltar, 0, 0);
  await enviar(pagina, [{ t: 'pointermove', id: 2, tipo: 'touch', x: m[0] + 150, y: m[1] + 20 }]);
  const destino = naTela(await camera(pagina), 0, 0);
  confere(
    Math.abs(destino[0] - origem[0] - 30) <= 1 && Math.abs(destino[1] - origem[1]) <= 1,
    `o dedo que fica navega sem salto (andou ${(destino[0] - origem[0]).toFixed(2)} px; devia 30)`,
  );
  await enviar(pagina, [{ t: 'pointerup', id: 2, tipo: 'touch', x: m[0] + 150, y: m[1] + 20 }]);

  // Palma: um dedo que encostou logo antes da caneta não deixa a câmera andada.
  await ajustar(pagina);
  const camPalma = await camera(pagina);
  const m2 = await meioDaFolha(pagina);
  await enviar(pagina, [
    { t: 'pointerdown', id: 3, tipo: 'touch', x: m2[0], y: m2[1] },
    { t: 'pointermove', id: 3, tipo: 'touch', x: m2[0] + 40, y: m2[1] },
  ]);
  confere(!mesmaCamera(camPalma, await camera(pagina)), 'o dedo mexeu a câmera antes da caneta (pré-condição)');
  await enviar(pagina, [{ t: 'pointerdown', id: 4, tipo: 'pen', x: m2[0] - 200, y: m2[1] - 150 }]);
  confere(mesmaCamera(camPalma, await camera(pagina)), 'o dedo logo antes da caneta é palma: a câmera volta ao que era');
  await enviar(pagina, [
    { t: 'pointerup', id: 4, tipo: 'pen', x: m2[0] - 200, y: m2[1] - 150 },
    { t: 'pointerup', id: 3, tipo: 'touch', x: m2[0] + 40, y: m2[1] },
  ]);

  // Troca de aba no meio do traço: não cria nada e não prende contato; o traço seguinte da caneta funciona.
  await ajustar(pagina);
  antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  cam = await camera(pagina);
  pts = pontosDoTraco(cam, [
    [-1500, -1000],
    [-500, -1000],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 5, tipo: 'pen', x: pts[0][0], y: pts[0][1] },
    ...pts.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 5, tipo: 'pen', x, y })),
  ]);
  await clicarAba(pagina, 'Planta');
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  depois = await exportarProjeto(pagina);
  confere(paredesNovas(antes, depois).length === 0, 'trocar de aba no meio do traço não cria nada');
  await tracar(pagina, [
    [-1500, -1000],
    [-500, -1000],
  ], { tipo: 'pen', id: 6 });
  depois = await exportarProjeto(pagina);
  confere(paredesNovas(antes, depois).length === 1, 'depois da troca de aba, um traço novo da caneta cria a parede');

  // O ponto sob os dedos fica parado na pinça (até 1 px).
  await ajustar(pagina);
  const camInicio = await camera(pagina);
  const m0 = await meioDaFolha(pagina);
  const W = noMundo(camInicio, m0[0], m0[1]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: m0[0] - 60, y: m0[1] },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: m0[0] + 60, y: m0[1] },
    { t: 'pointermove', id: 1, tipo: 'touch', x: m0[0] - 150, y: m0[1] - 40 },
    { t: 'pointermove', id: 2, tipo: 'touch', x: m0[0] + 210, y: m0[1] - 40 },
  ]);
  const onde = naTela(await camera(pagina), W.x, W.y);
  const meio1 = [m0[0] + 30, m0[1] - 40];
  confere(
    Math.abs(onde[0] - meio1[0]) <= 1 && Math.abs(onde[1] - meio1[1]) <= 1,
    `o ponto sob os dedos fica parado na pinça (${onde[0].toFixed(1)}, ${onde[1].toFixed(1)}; dedos em ${meio1[0]}, ${meio1[1]})`,
  );
  await enviar(pagina, [
    { t: 'pointerup', id: 1, tipo: 'touch', x: m0[0] - 150, y: m0[1] - 40 },
    { t: 'pointerup', id: 2, tipo: 'touch', x: m0[0] + 210, y: m0[1] - 40 },
  ]);
});

// Projetos novos: dois cliques em "Criar" criam um só; o segundo "Projeto novo" vira "Projeto-novo-2", com aviso.
await bloco('dois projetos novos', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  await pagina.evaluate(() => {
    const criar = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Criar');
    criar.click();
    criar.click();
  });
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  await pagina.locator('nav.projetos-abertos button.projetos-lista').click();
  await esperarLista(pagina);
  await pagina.waitForTimeout(500);
  const nomes = await pagina.$$eval('article.projeto h3', (hs) => hs.map((h) => h.textContent.trim()));
  confere(nomes.length === 1 && nomes[0] === 'Projeto-novo', `dois cliques em "Criar" criam um projeto só (${JSON.stringify(nomes)})`);

  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  confere(await botaoDaFaixa(pagina, 'Projeto-novo-2').isVisible().catch(() => false), 'o segundo "Projeto novo" vira Projeto-novo-2 na faixa');
  const texto = await pagina.innerText('body');
  confere(texto.includes('Já havia um projeto com esse nome') && texto.includes('“Projeto-novo-2”'), 'a pessoa é avisada do nome trocado');
  await irParaProjeto(pagina, 'Projeto-novo');
  const primeiro = await exportarProjeto(pagina);
  confere(Object.keys(primeiro.paredes).length === 0, 'o primeiro projeto continua intacto (sem paredes)');
});

// Tempo registrado na correção 11 (Chrome headless, WebGPU por software, 24/12/2026): 300 paredes, média de
// 57 ms e pior de 62 ms nos últimos 10 traços; total de 9,2 s. Abaixo de 100 ms por traço, então nada a apontar.
// 11. Desempenho: 300 traços (uma parede cada) no navegador; o tempo de cada um é medido até o quadro seguinte.
await bloco('desempenho com 300 paredes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  const cam = await camera(pagina);
  const tempos = await pagina.evaluate(
    async ({ cam: c, n }) => {
      const svg = document.querySelector('svg.folha');
      const naTela = (x, y) => [c.esquerda + c.a * x + c.e, c.topo + c.d * -y + c.f];
      const quadro = () => new Promise((r) => requestAnimationFrame(() => r()));
      const disparar = (eventos) => {
        for (const e of eventos) {
          svg.dispatchEvent(
            new PointerEvent(e.t, {
              pointerId: 1,
              pointerType: 'pen',
              isPrimary: true,
              clientX: e.x,
              clientY: e.y,
              button: 0,
              buttons: e.t === 'pointerup' ? 0 : 1,
              bubbles: true,
              cancelable: true,
            }),
          );
        }
      };
      const saida = [];
      for (let i = 0; i < n; i++) {
        const x0 = -6000 + (i % 20) * 600;
        const y0 = -6000 + Math.floor(i / 20) * 600;
        const [ax, ay] = naTela(x0, y0);
        const [bx, by] = naTela(x0 + 400, y0);
        const inicio = performance.now();
        disparar([
          { t: 'pointerdown', x: ax, y: ay },
          { t: 'pointermove', x: (ax + bx) / 2, y: (ay + by) / 2 },
          { t: 'pointerup', x: bx, y: by },
        ]);
        await quadro();
        saida.push(performance.now() - inicio);
      }
      return saida;
    },
    { cam, n: 300 },
  );
  const ultimos = tempos.slice(-10);
  const media = ultimos.reduce((soma, t) => soma + t, 0) / ultimos.length;
  const pior = Math.max(...ultimos);
  const total = tempos.reduce((soma, t) => soma + t, 0);
  console.log(
    `medida: ${tempos.length} traços; últimos 10 = média ${media.toFixed(1)} ms, pior ${pior.toFixed(1)} ms; total ${(total / 1000).toFixed(1)} s`,
  );
  const depois = await exportarProjeto(pagina);
  confere(Object.keys(depois.paredes).length === 300, `os 300 traços viraram 300 paredes (${Object.keys(depois.paredes).length})`);
});

// Correção 2 do PR 5a (correcoes2-pr5a.md). N1 está no bloco "obra do desktop" (desfazer e refazer).
// A contagem de formas da planta da folha, esperando até `condicao` valer (ou o prazo acabar). Sem planta, 0.
async function esperarFormas(pagina, condicao, limiteMs = 5_000) {
  const limite = Date.now() + limiteMs;
  let formas = NaN;
  while (Date.now() < limite) {
    formas = Number(
      await pagina.evaluate(() => document.querySelector('image.planta-croqui')?.getAttribute('data-formas') ?? '0'),
    );
    if (condicao(formas)) return formas;
    await pagina.waitForTimeout(100);
  }
  return formas;
}

// As linhas da faixa da folha: o texto de cada uma e se é a falha (a que tem o ×).
async function linhasDaFaixa(pagina) {
  return pagina.$$eval('.faixa-folha', (els) =>
    els.map((e) => ({ texto: e.innerText.trim(), falha: e.classList.contains('faixa-falha') })),
  );
}

// D1 (correção 2): a medida da folha. Com a palma apoiada (um dedo que encosta e fica), a barra acima cresce
// 160 px: a caneta mede de novo e a parede sai no lugar. Depois, sem palma: a folha cresce 100 px e a caneta
// desenha no lugar (sem pulo ao encostar). E a grade acompanha uma folha que muda de tamanho sem contato.
await bloco('medida da folha com palma', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  // A exportação vai à Planta e volta: fica antes da palma (a folha remontada perderia o contato).
  const antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  const cam0 = await camera(pagina);
  const palma = { id: 2, tipo: 'touch', x: cam0.esquerda + 400, y: cam0.topo + 400 };
  await enviar(pagina, [{ t: 'pointerdown', ...palma }]);
  // Algo acima da folha cresce 160 px (um espaçador na mesma seção), com a palma ainda apoiada.
  const alturaDoEspacador = (px) =>
    pagina.evaluate((altura) => {
      let espaco = document.querySelector('div.teste-espacador');
      if (!espaco) {
        espaco = document.createElement('div');
        espaco.className = 'teste-espacador';
        document.querySelector('.folha-caixa').before(espaco);
      }
      espaco.style.height = `${altura}px`;
    }, px);
    // Espera um quadro: a folha e a câmera são refeitas depois do layout.
  await alturaDoEspacador(160);
  await pagina.waitForTimeout(150);
  const cam1 = await camera(pagina);
  // A folha desce pelo espaçador (160 px) e mais 8 px do espaço entre os itens da seção.
  confere(cam1.topo - cam0.topo >= 160, `algo acima da folha cresceu 160 px com a palma apoiada (a folha desceu ${(cam1.topo - cam0.topo).toFixed(1)} px)`);
  const pts = pontosDoTraco(cam1, [
    [-1000, 0],
    [1000, 0],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'pen', x: pts[0][0], y: pts[0][1] },
    ...pts.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 1, tipo: 'pen', x, y })),
    ...pts.slice(4).map(([x, y]) => ({ t: 'pointermove', id: 1, tipo: 'pen', x, y })),
    { t: 'pointerup', id: 1, tipo: 'pen', x: pts.at(-1)[0], y: pts.at(-1)[1] },
  ]);
  // Com o traço acabado, a folha como está na tela: a parede nova tem de estar debaixo da caneta (até 4 px).
  const camFim = await camera(pagina);
  await enviar(pagina, [{ t: 'pointerup', ...palma }]);
  const depois = await exportarProjeto(pagina);
  const novas = paredesNovas(antes, depois);
  const p = novas.length === 1 ? depois.paredes[novas[0]] : null;
  const naFolha = (ponto) => {
    const [x, y] = naTela(camFim, ponto.x, ponto.y);
    return { x, y };
  };
  const debaixoDaCaneta = (ponto, alvo) => Math.hypot(ponto.x - alvo[0], ponto.y - alvo[1]) <= 4;
  const certa = p
    && ((debaixoDaCaneta(naFolha(p.inicio), pts[0]) && debaixoDaCaneta(naFolha(p.fim), pts.at(-1)))
      || (debaixoDaCaneta(naFolha(p.inicio), pts.at(-1)) && debaixoDaCaneta(naFolha(p.fim), pts[0])));
  confere(Boolean(certa), `com a palma apoiada, a parede nova sai debaixo da caneta, mesmo com a folha 168 px mais baixa (${p ? JSON.stringify([naFolha(p.inicio), naFolha(p.fim)]) : `${novas.length} paredes novas`})`);

  // Sem palma: a folha cresce mais 100 px e a caneta desenha no lugar, sem pular ao encostar.
  await alturaDoEspacador(260);
  const cam2 = await camera(pagina);
  const antes2 = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  const pts2 = pontosDoTraco(await camera(pagina), [
    [-1000, -900],
    [1000, -900],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 3, tipo: 'pen', x: pts2[0][0], y: pts2[0][1] },
    ...pts2.slice(1).map(([x, y]) => ({ t: 'pointermove', id: 3, tipo: 'pen', x, y })),
    { t: 'pointerup', id: 3, tipo: 'pen', x: pts2.at(-1)[0], y: pts2.at(-1)[1] },
  ]);
  const depois2 = await exportarProjeto(pagina);
  const novas2 = paredesNovas(antes2, depois2);
  const p2 = novas2.length === 1 ? depois2.paredes[novas2[0]] : null;
  const certa2 = p2 && ((perto(p2.inicio, { x: -1000, y: -900 }) && perto(p2.fim, { x: 1000, y: -900 })) || (perto(p2.inicio, { x: 1000, y: -900 }) && perto(p2.fim, { x: -1000, y: -900 })));
  confere(Boolean(certa2), `sem palma, a folha que cresceu 100 px não pula ao encostar a caneta (${p2 ? JSON.stringify([p2.inicio, p2.fim]) : `${novas2.length} paredes novas`}; câmera ${cam2.topo.toFixed(1)} px)`);

  // A grade acompanha a folha quando ela muda de tamanho sem nenhum contato (sem nova janela).
  await pagina.evaluate(() => document.querySelector('div.teste-espacador')?.remove());
  await pagina.$eval('.folha-caixa', (caixa) => {
    caixa.style.minHeight = '760px';
  });
  await pagina.waitForTimeout(300);
  const grade = await pagina.evaluate(() => {
    const folha = document.querySelector('svg.folha');
    const altura = folha.getBoundingClientRect().height - 2 * 1;
    const verticais = [...document.querySelectorAll('g.grade line')].filter((l) => l.getAttribute('x1') === l.getAttribute('x2'));
    return { altura, y2: verticais.map((l) => Number(l.getAttribute('y2'))) };
  });
  const acompanha = grade.y2.length > 0 && grade.y2.every((y) => Math.abs(y - grade.altura) <= 2);
  confere(acompanha, `a grade acompanha a folha que mudou de tamanho sem contato (folha ${grade.altura.toFixed(0)} px; linhas ${JSON.stringify(grade.y2.slice(0, 3))})`);
  await pagina.$eval('.folha-caixa', (caixa) => {
    caixa.style.minHeight = '';
  });
});

// Correção 3, item 1: a palma fica apoiada, a caneta desenha e sai, e um dedo desenha com a folha descendo 160 px
// no meio do traço. Os dois traços saem retas e no lugar: a medida da folha congela no início do gesto do dedo,
// e a palma que ficou não a solta quando a caneta sai.
await bloco('palma com traço de dedo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  const antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  const cam0 = await camera(pagina);
  const palma = { id: 2, tipo: 'touch', x: cam0.esquerda + 400, y: cam0.topo + 400 };
  await enviar(pagina, [{ t: 'pointerdown', ...palma }]);
  await tracar(pagina, [
    [-1000, 0],
    [1000, 0],
  ]);
  // "Desenhar com o dedo" ligado à mão (a caneta o desligou no primeiro contato).
  const botao = pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  if ((await botao.getAttribute('aria-pressed')) !== 'true') await botao.click();
  const cam1 = await camera(pagina);
  const pts = pontosDoTraco(cam1, [
    [-1000, -600],
    [1000, -600],
  ]);
  await enviar(pagina, [
    { t: 'pointerdown', id: 3, tipo: 'touch', x: pts[0][0], y: pts[0][1] },
    ...pts.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 3, tipo: 'touch', x, y })),
  ]);
  // A folha desce 160 px no meio do traço do dedo (o dedo continua no mesmo lugar da tela).
  await crescerAcimaDaFolha(pagina, 160);
  await enviar(pagina, [
    ...pts.slice(4).map(([x, y]) => ({ t: 'pointermove', id: 3, tipo: 'touch', x, y })),
    { t: 'pointerup', id: 3, tipo: 'touch', x: pts.at(-1)[0], y: pts.at(-1)[1] },
  ]);
  await enviar(pagina, [{ t: 'pointerup', ...palma }]);
  await removerEspacador(pagina);
  const depois = await exportarProjeto(pagina);
  const novas = paredesNovas(antes, depois);
  confere(novas.length === 2, `o traço da caneta e o do dedo criam 2 paredes, sem quebrar o do dedo (${novas.length})`);
  const retaEm = (y) =>
    novas.some((id) => {
      const p = depois.paredes[id];
      return (perto(p.inicio, { x: -1000, y }) && perto(p.fim, { x: 1000, y })) || (perto(p.inicio, { x: 1000, y }) && perto(p.fim, { x: -1000, y }));
    });
  confere(retaEm(0), 'a parede da caneta (com a palma apoiada) sai reta e no lugar');
  confere(retaEm(-600), `a parede do dedo, com a folha descendo 160 px no meio, sai reta e no lugar (${novas.map((id) => JSON.stringify([depois.paredes[id].inicio, depois.paredes[id].fim])).join(' ')})`);
});

// Correção 3, item 2: sem palma, a folha muda de tamanho (a barra cresce 100 px) e a caneta encosta. A câmera
// (o transform de g.camera) é a mesma antes e depois do pointerdown, e a folha não é remontada no meio.
await bloco('sem palma, o toque não move a câmera', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  const antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await pagina.$eval('.croqui-barra', (barra) => {
    barra.style.minHeight = '100px';
  });
  // Espera a folha medir de novo (o observador) antes de tirar a foto da câmera.
  await pagina.waitForTimeout(300);
  await pagina.evaluate(() => {
    document.querySelector('svg.folha').dataset.marca = 'mesma-folha';
  });
  const transformacao = () => pagina.evaluate(() => document.querySelector('g.camera').getAttribute('transform'));
  const cam = await camera(pagina);
  const pts = pontosDoTraco(cam, [
    [-1000, -900],
    [1000, -900],
  ]);
  const antesDoToque = await transformacao();
  await enviar(pagina, [{ t: 'pointerdown', id: 1, tipo: 'pen', x: pts[0][0], y: pts[0][1] }]);
  const depoisDoToque = await transformacao();
  const mesmaFolha = await pagina.evaluate(() => document.querySelector('svg.folha').dataset.marca === 'mesma-folha');
  confere(antesDoToque === depoisDoToque, `sem palma, o pointerdown da caneta não muda o transform de g.camera (${antesDoToque} -> ${depoisDoToque})`);
  confere(mesmaFolha, 'a folha não foi remontada no meio do toque');
  await enviar(pagina, [
    ...pts.slice(1).map(([x, y]) => ({ t: 'pointermove', id: 1, tipo: 'pen', x, y })),
    { t: 'pointerup', id: 1, tipo: 'pen', x: pts.at(-1)[0], y: pts.at(-1)[1] },
  ]);
  await pagina.$eval('.croqui-barra', (barra) => {
    barra.style.minHeight = '';
  });
  const depois = await exportarProjeto(pagina);
  const novas = paredesNovas(antes, depois);
  const p = novas.length === 1 ? depois.paredes[novas[0]] : null;
  const certa = p && ((perto(p.inicio, { x: -1000, y: -900 }) && perto(p.fim, { x: 1000, y: -900 })) || (perto(p.inicio, { x: 1000, y: -900 }) && perto(p.fim, { x: -1000, y: -900 })));
  confere(Boolean(certa), `a parede sai no lugar, sem pulo (${p ? JSON.stringify([p.inicio, p.fim]) : `${novas.length} paredes novas`})`);
});

// Correção 3, item 1 (b): um dedo navega, a folha muda de lugar, e o segundo dedo encosta: a câmera não pula.
await bloco('segundo dedo com a folha que mudou', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await pagina.waitForFunction(() => !document.querySelector('p.dica-folha'), null, { timeout: 10_000 });
  const botao = pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  if ((await botao.getAttribute('aria-pressed')) === 'true') await botao.click();
  const [mx, my] = await meioDaFolha(pagina);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: mx - 200, y: my },
    { t: 'pointermove', id: 1, tipo: 'touch', x: mx - 160, y: my },
  ]);
  await crescerAcimaDaFolha(pagina, 160);
  const transformacao = () => pagina.evaluate(() => document.querySelector('g.camera').getAttribute('transform'));
  const antes = await transformacao();
  await enviar(pagina, [{ t: 'pointerdown', id: 2, tipo: 'touch', x: mx + 150, y: my }]);
  const depois = await transformacao();
  confere(antes === depois, `o segundo dedo que encosta não move a câmera (${antes} -> ${depois})`);
  await enviar(pagina, [{ t: 'pointermove', id: 2, tipo: 'touch', x: mx + 150, y: my }]);
  confere((await transformacao()) === antes, 'o segundo dedo parado, na pinça, não move a câmera');
  await enviar(pagina, [
    { t: 'pointerup', id: 2, tipo: 'touch', x: mx + 150, y: my },
    { t: 'pointerup', id: 1, tipo: 'touch', x: mx - 160, y: my },
  ]);
  await removerEspacador(pagina);
  const fim = await exportarProjeto(pagina);
  confere(Object.keys(fim.paredes).length === 4, `os dedos não criaram parede (${Object.keys(fim.paredes).length} paredes)`);
});

// D2 (correção 2): com uma falha na faixa, a recusa de um traço aparece numa linha de informação (que some em 6 s);
// a falha fica (até o ×). S1: a faixa tem a largura do conteúdo, não a da folha inteira.
await bloco('recusa com falha na faixa', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  await ajustar(pagina);
  await tracar(pagina, RETANGULO);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await testeDoWorker(pagina, { falharProxima: 1 });
  await tracar(pagina, DIVISORIA);
  await pagina.waitForFunction(() => !!document.querySelector('.faixa-folha'), null, { timeout: 15_000 }).catch(() => {});
  let linhas = await linhasDaFaixa(pagina);
  confere(linhas.length === 1 && linhas[0].falha && linhas[0].texto.includes('Não foi possível guardar'), `a falha aparece na faixa, sozinha (${JSON.stringify(linhas)})`);
  // S1: a faixa não ocupa a folha inteira.
  const faixa = await pagina.locator('.faixa-folha').first().boundingBox();
  const folha = await pagina.locator('svg.folha').boundingBox();
  confere(faixa && folha && faixa.width < folha.width * 0.8, `a faixa tem a largura do conteúdo, não a da folha (faixa ${faixa?.width.toFixed(0)} px; folha ${folha?.width.toFixed(0)} px)`);
  // A recusa: a mesma aresta de cima. Com a falha na faixa, o motivo aparece numa linha a mais.
  await tracar(pagina, [
    [-2000, 1500],
    [2000, 1500],
  ]);
  await pagina.waitForFunction(() => document.querySelectorAll('.faixa-folha').length === 2, null, { timeout: 5_000 }).catch(() => {});
  linhas = await linhasDaFaixa(pagina);
  const comInformacao = linhas.length === 2 && linhas.some((l) => l.falha) && linhas.some((l) => !l.falha && l.texto.length > 0);
  confere(comInformacao, `a recusa aparece com a falha na faixa, em outra linha (${JSON.stringify(linhas)})`);
  await capturar(pagina, 'croqui-falha-e-recusa.png');
  // A informação some em 6 s; a falha fica.
  await pagina.waitForFunction(() => document.querySelectorAll('.faixa-folha').length === 1, null, { timeout: 10_000 }).catch(() => {});
  linhas = await linhasDaFaixa(pagina);
  confere(linhas.length === 1 && linhas[0].falha && linhas[0].texto.includes('Não foi possível guardar'), `a informação some em 6 s e a falha fica (${JSON.stringify(linhas)})`);
  await pagina.getByRole('button', { name: 'Fechar aviso', exact: true }).click();
  confere((await linhasDaFaixa(pagina)).length === 0, 'o × fecha a falha');
});

// S2 (correção 2): "Desenhar com o dedo" ligado muda a dica do projeto vazio; desligado, a dica da caneta.
await bloco('dica do dedo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina);
  const botao = pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  const SO_CANETA = 'Desenhe as paredes com a caneta. Elas saem retas.';
  const COM_DEDO = 'Desenhe as paredes com a caneta ou o dedo. Elas saem retas.';
  const conferir = async (rotulo) => {
    const pressionado = (await botao.getAttribute('aria-pressed')) === 'true';
    const dica = await pagina.locator('p.dica-folha').innerText().catch(() => null);
    confere(dica === (pressionado ? COM_DEDO : SO_CANETA), `${rotulo}: a dica é a de ${pressionado ? 'caneta ou dedo' : 'só caneta'} (${JSON.stringify(dica)})`);
    return pressionado;
  };
  const primeiro = await conferir('dedo como está ao abrir');
  await botao.click();
  confere((await botao.getAttribute('aria-pressed')) === String(!primeiro), 'o botão inverte o estado');
  await conferir('depois de inverter');
  await botao.click();
  await conferir('de volta ao estado inicial');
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
console.log('\nteste do croqui no iPad: tudo certo');
