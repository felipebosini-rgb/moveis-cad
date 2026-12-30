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
// Blocos do PR 5b (T1: cotas, medidas, aberturas e apagar; blocos "T1 ..." no fim do arquivo):
//  (a) cômodos com nome e área (m², 2 casas, vírgula) na folha, e a sala dividida mostra os dois;
//  (b) corrigir uma medida pelo painel: 3250 aparece na cota e no arquivo exportado; o passo se chama
//      "Corrigir medida" no Desfazer;
//  (c) uma medida travada não muda quando se corrige outra;
//  (d) corrigir a oposta de uma medida travada para um valor que não fecha: a recusa aparece, nada muda;
//  (e) obra com móveis: a correção que mexe em móvel pergunta antes ("Voltar" não muda nada; "Aplicar
//      assim mesmo" aplica). Depende de um nível no projeto (ver o relatório do PR 5b);
//  (f) porta, janela e vão por toque; a largura muda; virar a porta muda o lado; a ferramenta volta à Parede;
//  (g) apagar por toque: parede com abertura pergunta (Cancelar não muda nada), abertura sai direto, divisória
//      pergunta quais cômodos são afetados;
//  (h) desfazer e refazer: um passo por ação (a correção inteira volta de uma vez);
//  (i) a outra janela (só leitura) não abre o painel de medida: mostra o aviso;
//  (j) teclado físico: 3, 2, 5, 0 e Enter aplicam 3250; Esc fecha o painel sem aplicar;
//  (k) layout nas duas orientações (1180x820 e 820x1180): barra com até duas linhas, folha de 480 px ou mais,
//      sem rolagem lateral;
//  (l) sala em L: cotas, porta e janela; salva, reabre e as cotas corrigidas continuam; cantos a 90 graus.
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

async function novoContexto(navegador, viewport = OPCOES_IPAD.viewport) {
  const contexto = await navegador.newContext({ ...OPCOES_IPAD, viewport });
  await contexto.addInitScript(GANCHO);
  return contexto;
}

function arquivo(nome, bytes) {
  return { name: nome, mimeType: 'application/octet-stream', buffer: bytes };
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

async function esperarTexto(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction((t) => document.body.innerText.includes(t), texto, { timeout: limiteMs });
}

// Erro de captura é falha do teste (S1): não se engole.
async function capturar(pagina, nome) {
  await pagina.screenshot({ path: join(CAPTURAS, nome) }).catch((erro) => confere(false, `captura ${nome} falhou: ${erro.message}`));
}

// Correção 2 do PR 5b: contagens e atalhos dos blocos de baixo (ver o cabeçalho).
const semNivel = (exportado) => Object.keys(exportado.niveis ?? {}).length === 0;
const contarAberturas = (exportado) => Object.keys(exportado.aberturas ?? {}).length;
const contarParedes = (exportado) => Object.keys(exportado.paredes ?? {}).length;
const transformacaoDaCamera = (pagina) => pagina.evaluate(() => document.querySelector('g.camera').getAttribute('transform'));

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
    await irParaALista(pagina);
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

// No celular a barra de baixo não tem "Ajustar": ele fica no "Mais", que fecha ao tocar. No iPad é a barra de sempre.
async function ajustar(pagina) {
  if ((await pagina.locator('.barra-de-baixo').count()) > 0) await abrirMais(pagina);
  await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
}

// O botão "Mais" da barra de baixo abre o painel `section[aria-label="Mais"]`; "Fechar" (o rodapé) o fecha.
async function abrirMais(pagina) {
  await pagina.getByRole('button', { name: 'Mais', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
}

async function fecharMais(pagina) {
  await pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Fechar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Mais"]', { state: 'detached', timeout: 5_000 });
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

// "Desenhar com o dedo" fica no "Mais" do celular: liga se estiver desligado, fecha o painel e diz se ficou ligado.
async function ligarDedoPeloMais(pagina) {
  await abrirMais(pagina);
  const botao = pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  if ((await botao.getAttribute('aria-pressed')) !== 'true') await botao.click();
  const ligado = (await botao.getAttribute('aria-pressed')) === 'true';
  await fecharMais(pagina);
  return ligado;
}

// Abre o projeto de dois níveis (o mesmo da C1), na aba Croqui, enquadrado.
async function abrirDoisNiveis(pagina) {
  const DOIS = await readFile(join(AQUI, 'dados', 'dois-niveis.axarq'));
  await pagina.setInputFiles('input[type=file]', [arquivo('dois-niveis.axarq', DOIS)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("dois-niveis")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
}

// Dois retângulos (caixas de `getBoundingClientRect`) se cruzam?
const caixasSeCruzam = (a, b) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

// Luminância relativa e contraste (WCAG) de duas cores `rgb(r, g, b)` computadas pelo navegador.
function luminancia(cor) {
  const [r, g, b] = cor
    .match(/\d+(\.\d+)?/g)
    .slice(0, 3)
    .map((c) => {
      const s = Number(c) / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contraste(texto, fundo) {
  const [maior, menor] = [luminancia(texto), luminancia(fundo)].sort((x, y) => y - x);
  return (maior + 0.05) / (menor + 0.05);
}

// A cor do texto e a do fundo de cada botão da barra de baixo (o fundo é o do próprio botão ou o do primeiro pai com cor).
async function coresDaBarraDeBaixo(pagina) {
  return pagina.$$eval('.ferramentas-de-baixo button', (els) =>
    els.map((e) => {
      const texto = getComputedStyle(e.querySelector('span') ?? e).color;
      let no = e;
      let fundo = getComputedStyle(no).backgroundColor;
      while (fundo === 'rgba(0, 0, 0, 0)' && no.parentElement) {
        no = no.parentElement;
        fundo = getComputedStyle(no).backgroundColor;
      }
      return { nome: e.getAttribute('aria-label') ?? e.textContent.trim(), texto, fundo };
    }),
  );
}

// Contraste de 4,5 ou mais no texto dos 7 botões da barra de baixo, no estado atual (e todos com fundo).
async function conferirContrastes(pagina, rotulo) {
  const cores = await coresDaBarraDeBaixo(pagina);
  const semFundo = cores.filter((c) => c.fundo === 'rgba(0, 0, 0, 0)').map((c) => c.nome);
  const pior = Math.min(...cores.map((c) => (c.fundo === 'rgba(0, 0, 0, 0)' ? 0 : contraste(c.texto, c.fundo))));
  confere(cores.length === 7 && semFundo.length === 0 && pior >= 4.5, `${rotulo}: 7 botões, todos com fundo, e o pior contraste é ${pior.toFixed(2)} (>= 4,5)`);
}

// A faixa de opções da ferramenta: altura, se cada parte cabe dentro dela, se corta, e o texto.
async function opcoesCabem(pagina) {
  return pagina.evaluate(() => {
    const caixa = document.querySelector('.opcoes-da-ferramenta');
    if (!caixa) return null;
    const r = caixa.getBoundingClientRect();
    const dentro = Array.from(caixa.querySelectorAll('*')).every((el) => {
      const q = el.getBoundingClientRect();
      return q.width === 0 || (q.top >= r.top - 0.5 && q.bottom <= r.bottom + 0.5 && q.left >= r.left - 0.5 && q.right <= r.right + 0.5);
    });
    const cortado = caixa.scrollHeight > caixa.clientHeight + 0.5 || caixa.scrollWidth > caixa.clientWidth + 0.5;
    return { altura: Math.round(r.height), dentro, cortado, texto: caixa.innerText.trim() };
  });
}

// Um espaçador acima da folha (na mesma seção): a folha desce `px` pixels, como quando algo acima dela cresce.
// Espera um pouco para o observador da folha medir de novo.
async function crescerAcimaDaFolha(pagina, px) {
  await pagina.evaluate((altura) => {
    let espaco = document.querySelector('div.teste-espacador');
    if (!espaco) {
      espaco = document.createElement('div');
      espaco.className = 'teste-espacador';
      (document.querySelector('body.tablet section.croqui-secao') ?? document.querySelector('.folha-caixa')).before(espaco);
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
  const onde = await abrirMaisDoProjeto(pagina);
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    onde.getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  const caminho = join(PASTA_TEMP, `exp-${Date.now()}-${Math.random().toString(36).slice(2)}.axarq`);
  await download.saveAs(caminho);
  if (atual) await clicarAba(pagina, atual);
  if (atual === 'Planta' || atual === '3D') await fecharMaisDoProjeto(pagina);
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

// Voltar à lista (o "Projetos"): no tablet o botão está no cabeçalho `header.barra-celular` (não há
// `nav.projetos-abertos` na tela do croqui); fora dele, no `nav.projetos-abertos`. Clica o que estiver visível.
async function irParaALista(pagina) {
  const botoes = pagina.locator('nav.projetos-abertos button.projetos-lista, header.barra-celular button.projetos-lista');
  const quantos = await botoes.count();
  for (let i = 0; i < quantos; i += 1) {
    if (await botoes.nth(i).isVisible()) {
      await botoes.nth(i).click();
      break;
    }
  }
  await esperarLista(pagina);
}

// Com `header.barra-celular` na tela e a lista fechada, o nome do projeto (`.nome-do-projeto`) abre a lista dos
// abertos; com ela aberta, não faz nada (o toque a fecharia). Imita `abrirListaDeAbertos` de `abas.mjs`.
async function abrirListaDeAbertos(pagina) {
  if (await pagina.locator('section.lista-de-abertos').isVisible().catch(() => false)) return;
  await pagina.locator('button.nome-do-projeto').click();
  await pagina.waitForSelector('section.lista-de-abertos', { state: 'visible', timeout: 20_000 });
}

// "Como desenhar" fica dentro do "Mais" (`section[aria-label="Mais"]`): abre o Mais e toca em "Como desenhar".
async function abrirComoDesenhar(pagina) {
  await abrirMais(pagina);
  await pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Como desenhar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Como desenhar"]', { timeout: 5_000 });
}

// No tablet o nome do projeto da frente fica no cabeçalho (`header.barra-celular .nome-do-projeto`), não na faixa.
// Confere que o nome começa o texto do cabeçalho e que aparece na lista dos abertos (que abre pelo nome e fecha pelo nome).
async function nomeNoCabecalho(pagina, base) {
  const texto = ((await pagina.locator('header.barra-celular .nome-do-projeto').textContent()) ?? '').trim();
  await abrirListaDeAbertos(pagina);
  const nomesNaLista = await pagina.$$eval('section.lista-de-abertos .projeto-aberto-nome', (els) => els.map((e) => e.textContent.trim()));
  await pagina.locator('header.barra-celular .nome-do-projeto').click();
  await pagina.waitForSelector('section.lista-de-abertos', { state: 'hidden', timeout: 20_000 });
  return { comecaComNome: texto.startsWith(base), naLista: nomesNaLista.includes(base), texto };
}

const EXEMPLO_BYTES = await readFile(EXEMPLO);
const OBRA_BYTES = await readFile(OBRA);

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });
const errosGerais = [];

// `viewport` (opcional) troca a tela do contexto do bloco; sem ele, é o iPad de 1180 x 820.
// AXIORDOS_SO=C3 roda só os blocos cujo nome começa por C3; AXIORDOS_PARTE=2/4 roda a segunda de quatro partes (para
// rodar as quatro ao mesmo tempo). Sem elas, roda tudo. Se nenhum bloco rodar, o teste falha.
const SO = process.env.AXIORDOS_SO ?? '';
const [PARTE, PARTES] = (process.env.AXIORDOS_PARTE ?? '1/1').split('/').map(Number);
let blocosVistos = 0;
let blocosRodados = 0;
function pulaBloco(nome) {
  if (SO && !nome.startsWith(SO)) return true;
  blocosVistos += 1;
  if ((blocosVistos - 1) % PARTES !== PARTE - 1) return true;
  blocosRodados += 1;
  return false;
}

async function bloco(nome, corpo, viewport) {
  if (pulaBloco(nome)) return;
  const contexto = await novoContexto(navegador, viewport);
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
  const nomeNovo = await nomeNoCabecalho(pagina, 'Projeto-novo');
  confere(nomeNovo.comecaComNome && nomeNovo.naLista, `o projeto novo aparece como "Projeto-novo" no cabeçalho e na lista (${JSON.stringify(nomeNovo)})`);
  await pagina.waitForSelector('p.dica-folha', { timeout: 20_000 });
  // A dica é a da caneta, ou a da caneta e do dedo quando "Desenhar com o dedo" está ligado (ver S2, abaixo).
  confere(/^Desenhe as paredes com a caneta( ou o dedo)?\. Elas saem retas\.\nArco na parede vira porta, retângulo vira janela, rabisco apaga\.$/.test((await pagina.innerText('p.dica-folha')).trim()), 'a dica do projeto vazio aparece na folha, com a segunda linha dos gestos (PR 6b)');
  await esperarRodape(pagina, 'Guardado só aqui');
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
  await esperarRodape(pagina, 'Guardado só aqui');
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
  await esperarRodape(pagina, 'Guardado só aqui');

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
  confere(fundoLigado === 'rgb(223, 240, 238)', `"Desenhar com o dedo" ligado tem fundo cheio (${fundoLigado})`);
  await tracar(pagina, DENTRO_DA_SALA, { tipo: 'touch', id: 3 });
  c = await contagem(pagina);
  confere(c.paredes === 6, `um dedo com o botão ligado desenha uma parede (${c.paredes})`);
  await capturar(pagina, 'croqui-dedo.png');
  await pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true }).click();
  confere((await pagina.getAttribute('button[aria-pressed]', 'aria-pressed')) === 'false', 'desligado à mão, o dedo volta a navegar');
  const fundoDesligado = await pagina.$eval('button[aria-pressed]', (b) => getComputedStyle(b).backgroundColor);
  confere(fundoDesligado !== 'rgb(223, 240, 238)', `desligado, o botão não tem o fundo cheio (${fundoDesligado})`);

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
  await esperarRodape(pagina, 'Guardado só aqui');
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
  await esperarRodape(pagina, 'Guardado só aqui');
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
  await irParaALista(pagina);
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
  await esperarRodape(pagina, 'Guardado só aqui');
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
  confere((await outra.innerText('.faixa-folha')).includes('Aberto em outra janela deste aparelho: só leitura.'), 'a outra janela, desenhando, vê o aviso de só leitura');
  c = await contagem(outra);
  confere(c.paredes === 7, `a outra janela não mudou o projeto (${c.paredes} paredes)`);
  await capturar(outra, 'croqui-so-leitura.png');
  await outra.close();
});

// 13. O projeto do desktop: um traço não altera o que já estava (contagem antes e depois).
await bloco('obra do desktop', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', OBRA_BYTES)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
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
  const alturaDaFolha2 = () => pagina.evaluate(() => Math.round(document.querySelector('svg.folha').getBoundingClientRect().height));
  const altura2 = await alturaDaFolha2();
  await enviar(pagina, [
    { t: 'pointerdown', id: 2, tipo: 'pen', x: pts2[0][0], y: pts2[0][1] },
    ...pts2.slice(1, 4).map(([x, y]) => ({ t: 'pointermove', id: 2, tipo: 'pen', x, y })),
  ]);
  await pagina.$eval('.barra-do-pe', (barra) => {
    barra.style.minHeight = '160px';
  });
  const alturaNoMeio2 = await alturaDaFolha2();
  confere(alturaNoMeio2 < altura2, `a barra cresceu e a folha encolheu no meio do traço (${altura2} e ${alturaNoMeio2})`);
  await enviar(pagina, [
    ...pts2.slice(4).map(([x, y]) => ({ t: 'pointermove', id: 2, tipo: 'pen', x, y })),
    { t: 'pointerup', id: 2, tipo: 'pen', x: pts2.at(-1)[0], y: pts2.at(-1)[1] },
  ]);
  await pagina.$eval('.barra-do-pe', (barra) => {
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
  await esperarRodape(pagina, 'Guardado só aqui');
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
  await irParaALista(pagina);
  await esperarLista(pagina);
  await pagina.waitForTimeout(500);
  const nomes = await pagina.$$eval('article.projeto h3', (hs) => hs.map((h) => h.textContent.trim()));
  confere(nomes.length === 1 && nomes[0] === 'Projeto-novo', `dois cliques em "Criar" criam um projeto só (${JSON.stringify(nomes)})`);

  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  const nomeDois = await nomeNoCabecalho(pagina, 'Projeto-novo-2');
  confere(nomeDois.comecaComNome && nomeDois.naLista, `o segundo "Projeto novo" vira Projeto-novo-2 no cabeçalho e na lista (${JSON.stringify(nomeDois)})`);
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
        (document.querySelector('body.tablet section.croqui-secao') ?? document.querySelector('.folha-caixa')).before(espaco);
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
  const alturaFolhaAntes = await pagina.evaluate(() => Math.round(document.querySelector('svg.folha').getBoundingClientRect().height));
  await pagina.$eval('.barra-do-pe', (barra) => {
    barra.style.minHeight = '100px';
  });
  // Espera a folha medir de novo (o observador) antes de tirar a foto da câmera.
  await pagina.waitForTimeout(300);
  // Sem a folha mudar de altura, o teste não prova nada: confere que a barra do pé mexeu nela.
  const alturaFolhaDepois = await pagina.evaluate(() => Math.round(document.querySelector('svg.folha').getBoundingClientRect().height));
  confere(alturaFolhaDepois !== alturaFolhaAntes, `a barra do pé de 100 px muda a altura da folha (${alturaFolhaAntes} -> ${alturaFolhaDepois})`);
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
  await pagina.$eval('.barra-do-pe', (barra) => {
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
  await esperarRodape(pagina, 'Guardado só aqui');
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
  const GESTOS = 'Arco na parede vira porta, retângulo vira janela, rabisco apaga.';
  const SO_CANETA = `Desenhe as paredes com a caneta. Elas saem retas.\n${GESTOS}`;
  const COM_DEDO = `Desenhe as paredes com a caneta ou o dedo. Elas saem retas.\n${GESTOS}`;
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

// ---------------------------------------------------------------------------------------------------------
// T1, PR 5b: cotas, medida (corrigir e travar), porta/janela/vão por toque, apagar, nome e área dos cômodos.
// Os blocos (a) a (l) do contrato: (a) nome e área; (b) corrigir e exportar; (c) travada não muda; (d) travas
// que não fecham; (e) obra com móveis pergunta antes; (f) porta, janela e vão; (g) apagar; (h) desfazer um
// passo por ação; (i) só leitura; (j) teclado físico; (k) layout nas duas orientações; (l) sala em L salva e
// reaberta, com cantos de 90 graus.
// ---------------------------------------------------------------------------------------------------------

// Um toque (pontos de um ponteiro, sem traço) em pixels da página.
async function tocarPx(pagina, x, y, tipo = 'touch', id = 1) {
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x, y },
    { t: 'pointerup', id, tipo, x, y },
  ]);
}

// Um toque num ponto do mundo (mm).
async function tocarMm(pagina, x, y, tipo = 'touch') {
  const cam = await camera(pagina);
  const [px, py] = naTela(cam, x, y);
  await tocarPx(pagina, px, py, tipo);
}

// O centro, em pixels da página, do texto da cota de valor `valor` (ou `null` se ela não está na folha).
async function centroDaCota(pagina, valor) {
  const caixa = await pagina
    .locator('g.cotas g.cota text.cota-valor')
    .filter({ hasText: new RegExp(`^${valor}( \\?)?$`) })
    .first()
    .boundingBox()
    .catch(() => null);
  return caixa ? [caixa.x + caixa.width / 2, caixa.y + caixa.height / 2] : null;
}

// Os textos de todas as cotas da folha (o que a pessoa lê).
async function valoresDasCotas(pagina) {
  return pagina.$$eval('g.cotas g.cota text.cota-valor', (els) => els.map((e) => e.textContent));
}

// Toca numa cota pelo valor e espera o painel "Corrigir medida".
async function abrirCota(pagina, valor) {
  const ponto = await centroDaCota(pagina, valor);
  if (!ponto) throw new Error(`a cota ${valor} não está na folha`);
  await tocarPx(pagina, ponto[0], ponto[1]);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
}

// Digita no teclado próprio do painel (o campo ativo recebe os toques).
async function digitarNoTeclado(pagina, texto) {
  const teclado = pagina.getByRole('group', { name: 'Teclado da medida' });
  for (const c of texto) {
    await teclado.getByRole('button', { name: c === '.' ? ',' : c, exact: true }).click();
  }
}

function ferramenta(pagina, nome) {
  return pagina.getByRole('radio', { name: nome, exact: true });
}

// Comprimento de cada aresta de um cômodo do arquivo exportado (mm).
function arestasDoComodo(comodo) {
  const c = comodo.contorno;
  return c.map((p, i) => Math.hypot(c[(i + 1) % c.length].x - p.x, c[(i + 1) % c.length].y - p.y));
}

// Cosseno do ângulo entre duas arestas seguidas de um cômodo (0 = ângulo reto).
function cossenosDosCantos(comodo) {
  const c = comodo.contorno;
  const n = c.length;
  const saida = [];
  for (let i = 0; i < n; i++) {
    const a = c[i];
    const b = c[(i + 1) % n];
    const d = c[(i + 2) % n];
    const u = [b.x - a.x, b.y - a.y];
    const v = [d.x - b.x, d.y - b.y];
    const cos = (u[0] * v[0] + u[1] * v[1]) / (Math.hypot(...u) * Math.hypot(...v));
    saida.push(cos);
  }
  return saida;
}

// Espera a faixa da folha mostrar um texto.
async function esperarAvisoDaFolha(pagina, texto, limiteMs = 5_000) {
  await pagina.waitForFunction((t) => document.querySelector('.faixa-folha')?.textContent?.includes(t) ?? false, texto, { timeout: limiteMs }).catch(() => {});
  return (await avisoDaFolha(pagina))?.includes(texto) ?? false;
}

// Uma sala de 4 x 3 m, com a divisória (dois cômodos) ou sem ela, já enquadrada.
async function salaComDivisoria(pagina, { divisoria = true } = {}) {
  await tracar(pagina, RETANGULO);
  if (divisoria) await tracar(pagina, DIVISORIA, { id: 2 });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
}

await bloco('T1 nome e área dos cômodos', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Sala dividida');
  await salaComDivisoria(pagina);
  await pagina.waitForSelector('text.rotulo-area', { timeout: 10_000 }).catch(() => {});
  const nomes = await pagina.$$eval('text.rotulo-nome', (els) => els.map((e) => e.textContent));
  const areas = await pagina.$$eval('text.rotulo-area', (els) => els.map((e) => e.textContent));
  confere(nomes.length === 2 && areas.length === 2, `(a) sala dividida mostra dois nomes e duas áreas (${JSON.stringify(nomes)} ${JSON.stringify(areas)})`);
  confere(areas.every((t) => /^\d+,\d{2} m²$/.test(t)), '(a) as áreas saem com 2 casas e vírgula');
  await capturar(pagina, 'croqui-cotas-sala.png');
});

await bloco('T1 corrigir medida e o arquivo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Medida');
  await salaComDivisoria(pagina, { divisoria: false });
  const antes = await valoresDasCotas(pagina);
  const alvo = antes[0];
  await abrirCota(pagina, alvo);
  await capturar(pagina, 'croqui-painel-medida.png');
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  const depois = await valoresDasCotas(pagina);
  confere(depois.includes('3250'), `(b) a cota lê 3250 depois de corrigir (${JSON.stringify(depois)})`);
  const projeto = await exportarProjeto(pagina);
  const medidas = Object.values(projeto.comodos).flatMap(arestasDoComodo);
  confere(medidas.some((m) => Math.abs(m - 3250) < 0.5), `(b) o arquivo exportado tem a medida de 3250 mm (${medidas.map((m) => m.toFixed(1)).join(', ')})`);
  // (h) de passagem: a correção é um passo de desfazer, com o nome do passo no botão.
  const desfazer = pagina.getByRole('button', { name: /^Desfazer/ });
  confere((await desfazer.getAttribute('aria-label'))?.includes('Corrigir medida'), '(h) o passo se chama "Corrigir medida" no Desfazer');
});

await bloco('T1 travada não muda ao corrigir outra', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Travada');
  await salaComDivisoria(pagina, { divisoria: false });
  // Retângulo 4003 x 3015: as duas horizontais leem 4003 e as verticais, 3015.
  const iniciais = await valoresDasCotas(pagina);
  const horizontal = iniciais[0];
  const vertical = iniciais.find((v) => v !== horizontal);
  await abrirCota(pagina, horizontal);
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  // A cota corrigida (3250) ficou travada: a outra cota muda sem ela mudar.
  await abrirCota(pagina, vertical);
  await digitarNoTeclado(pagina, '2500');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  const valores = await valoresDasCotas(pagina);
  confere(valores.includes('3250') && valores.includes('2500'), `(c) a travada (3250) não muda quando a outra vira 2500 (${JSON.stringify(valores)})`);
});

await bloco('T1 travas que não fecham', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Travas');
  await salaComDivisoria(pagina, { divisoria: false });
  const [alvo] = await valoresDasCotas(pagina);
  await abrirCota(pagina, alvo);
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  // A cota corrigida (3250) fica travada, e a oposta (a mesma parede) também lê 3250. Corrigir a oposta
  // para 2000 não fecha com a trava: a recusa aparece no painel e nada muda.
  const antes = await valoresDasCotas(pagina);
  const posicoes = antes.map((v, i) => (v === '3250' ? i : -1)).filter((i) => i >= 0);
  confere(posicoes.length === 2, `(d) as duas horizontais leem 3250 depois da correção (${JSON.stringify(antes)})`);
  const oposta = pagina.locator('g.cotas g.cota text.cota-valor').nth(posicoes[posicoes.length - 1]);
  const caixa = await oposta.boundingBox();
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await digitarNoTeclado(pagina, '2000');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"] [role=alert]', { timeout: 5_000 }).catch(() => {});
  const aviso = await pagina.locator('section[aria-label="Corrigir medida"] [role=alert]').innerText().catch(() => '');
  confere(aviso.includes('travad'), `(d) a recusa aparece no painel (${JSON.stringify(aviso)})`);
  const depois = await valoresDasCotas(pagina);
  confere(JSON.stringify(antes) === JSON.stringify(depois), '(d) nada muda quando as travas não fecham');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
});

await bloco('T1 obra com móveis pergunta antes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', OBRA_BYTES)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  // A obra do desktop não tem nível e nenhum traço foi feito: as cotas aparecem mesmo assim (nível provisório).
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const antes = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  await digitarNoTeclado(pagina, String(Number(valor.replace(',', '.').split(' ')[0]) + 200));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('.painel-pergunta', { timeout: 5_000 });
  const frases = await pagina.$$eval('.painel-pergunta .painel-frase', (els) => els.map((e) => e.textContent));
  confere(frases.some((f) => /mudar\.$/.test(f)), `(e) a pergunta antes de aplicar diz o que muda (${JSON.stringify(frases)})`);
  const titulo = await pagina.locator('.painel-pergunta .painel-rotulo').innerText().catch(() => '');
  confere(titulo === 'Confira antes de aplicar:', `(e) a confirmação começa com "Confira antes de aplicar:" (${JSON.stringify(titulo)})`);
  const primeira = await pagina.locator('.painel-pergunta .painel-frase').first().innerText().catch(() => '');
  confere(/^Medida: \d+ → \d+ mm$/.test(primeira), `(e) a primeira linha diz a medida de e para (${JSON.stringify(primeira)})`);
  await capturar(pagina, 'croqui-confirmacao.png');
  const valoresAntes = await valoresDasCotas(pagina);
  await pagina.getByRole('button', { name: 'Voltar', exact: true }).click();
  confere(JSON.stringify(await valoresDasCotas(pagina)) === JSON.stringify(valoresAntes) && (await pagina.locator('.painel-pergunta').count()) === 0, '(e) "Voltar" não muda nada e volta ao campo');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.getByRole('button', { name: 'Aplicar assim mesmo', exact: true }).click();
  await fecharProximaMedida(pagina);
  const depois = await exportarProjeto(pagina);
  confere(!isDeepStrictEqual(antes, depois), '(e) "Aplicar assim mesmo" muda o projeto');
  confere(Object.keys(depois.niveis ?? {}).length === Object.keys(antes.niveis ?? {}).length, '(e) a obra sem nível não ganha nível novo');
  await capturar(pagina, 'croqui-obra-desktop.png');
});

await bloco('T1 porta, janela e vão por toque', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aberturas');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1000, 1500);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(f) tocar na parede com Porta abre o painel da porta');
  await capturar(pagina, 'croqui-painel-porta.png');
  confere((await ferramenta(pagina, 'Parede').getAttribute('aria-checked')) === 'true', '(f) depois de criar a porta, a ferramenta volta a Parede');
  await digitarNoTeclado(pagina, '900');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
  let projeto = await exportarProjeto(pagina);
  const portas = Object.values(projeto.aberturas);
  confere(portas.length === 1 && portas[0].tipo === 'porta' && portas[0].largura === 900, `(f) a porta entra no arquivo e a largura muda para 900 (${JSON.stringify(portas.map((a) => [a.tipo, a.largura]))})`);
  const sentidoAntes = JSON.stringify(portas[0].sentido);
  await tocarMm(pagina, -1000, 1500);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Abrir para o outro lado', exact: true }).click();
  projeto = await exportarProjeto(pagina);
  confere(JSON.stringify(Object.values(projeto.aberturas)[0].sentido) !== sentidoAntes, '(f) virar a porta muda o lado em que ela abre');
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 2000, -800);
  await pagina.waitForSelector('section[aria-label="Janela na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Janela na parede"]').count()) === 1, '(f) a janela abre pelo toque na parede');
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  await ferramenta(pagina, 'Vão').click();
  await tocarMm(pagina, -1000, -1500);
  await pagina.waitForSelector('section[aria-label="Vão na parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 0);
  confere((await esperarAvisoDaFolha(pagina, 'Toque ou arraste na parede em que a porta fica.')), '(f) toque longe de parede recusa com a frase da porta');
  projeto = await exportarProjeto(pagina);
  confere(Object.keys(projeto.aberturas).length === 3, `(f) o toque longe não criou nada (${Object.keys(projeto.aberturas).length} aberturas)`);
});

// Ferramenta "Selecionar" (contrato 6b, sobre o 6a): com ela ligada, nenhum contato desenha. Tocar abre o painel da
// parede, da porta ou da medida; arrastar com caneta, dedo ou mouse move a vista.
const FRASE_DO_SELECIONAR = 'Toque numa parede, porta, janela ou medida.';
const PAINEL_DA_PAREDE = 'section[aria-label="Parede"]';
const PAINEL_DA_PORTA = 'section[aria-label="Porta na parede"]';
const PAINEL_DA_MEDIDA = 'section[aria-label="Corrigir medida"]';

// Um arraste na horizontal, de `de` (px) por `px` pixels, com o ponteiro `tipo`. Antes de soltar, devolve o que a
// tinta da folha guarda (tem de ser vazio: nada é desenhado durante o arraste).
async function arrasteSelecionar(pagina, tipo, id, de, px) {
  const ate = [de[0] + px, de[1]];
  await enviar(pagina, arrastePx(id, tipo, de, ate));
  const tinta = await pagina.$eval('svg.folha polyline.tinta', (e) => (e.getAttribute('points') ?? '').trim());
  await enviar(pagina, [{ t: 'pointerup', id, tipo, x: ate[0], y: ate[1] }]);
  return tinta;
}

// "Desenhar com o dedo" na barra do iPad: deixa o botão como `ligado`; devolve se ficou assim.
async function dedoComo(pagina, ligado) {
  const botao = pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  if ((await botao.getAttribute('aria-pressed')) !== String(ligado)) await botao.click();
  const estado = await botao.getAttribute('aria-pressed');
  if (estado !== String(ligado)) console.log(`   (dedo: aria-pressed ${estado}, esperado ${ligado})`);
  return estado === String(ligado);
}

// Se a ferramenta Selecionar é a ligada; se não for, diz qual é (as ligadas, pelo aria-checked).
async function selecionarLigada(pagina) {
  const ligadas = await pagina.$$eval('[role=radio][aria-checked="true"]', (els) => els.map((e) => e.getAttribute('aria-label') ?? e.textContent.trim()));
  if (!ligadas.includes('Selecionar')) console.log(`   (ferramenta ligada agora: ${JSON.stringify(ligadas)})`);
  return ligadas.includes('Selecionar');
}

// Espera o painel abrir (`deveAbrir`) ou fechar, e devolve se ele está aberto.
async function esperaPainel(pagina, seletor, deveAbrir) {
  await pagina.waitForSelector(seletor, { state: deveAbrir ? 'attached' : 'detached', timeout: 3_000 }).catch(() => {});
  return (await pagina.locator(seletor).count()) > 0;
}

await bloco('selecionar: tocar abre, arrastar move, nada é desenhado (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Selecionar-tocar');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1000, 1500);
  await pagina.waitForSelector(PAINEL_DA_PORTA, { timeout: 5_000 });
  await digitarNoTeclado(pagina, '900');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector(PAINEL_DA_PORTA, { state: 'detached', timeout: 5_000 }).catch(() => {});
  confere((await ferramenta(pagina, 'Parede').getAttribute('aria-checked')) === 'true', 'com a porta criada, a ferramenta ligada é Parede');
  const antes = await exportarProjeto(pagina);
  confere(contarAberturas(antes) === 1, `a sala tem uma porta antes do gesto (${contarAberturas(antes)})`);

  await ferramenta(pagina, 'Selecionar').click();
  confere(await selecionarLigada(pagina), 'Selecionar fica ligada');
  // A folha é montada de novo ao trocar de aba e ao salvar: Selecionar continua ligada, e Porta volta a Parede, como sempre.
  await clicarAba(pagina, 'Planta');
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  confere(await selecionarLigada(pagina), 'depois de ir à Planta e voltar, Selecionar continua ligada');
  await pagina.getByRole('button', { name: /^Salvar/ }).first().click();
  await esperarRodape(pagina, 'Guardado só aqui');
  confere(await selecionarLigada(pagina), 'depois de salvar, Selecionar continua ligada');
  await ferramenta(pagina, 'Porta').click();
  await clicarAba(pagina, 'Planta');
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  confere((await ferramenta(pagina, 'Parede').getAttribute('aria-checked')) === 'true', 'com Porta, ir à Planta e voltar religa Parede');
  await ferramenta(pagina, 'Selecionar').click();
  const faixa = ((await pagina.locator('.opcoes-da-ferramenta').first().innerText().catch(() => '')) ?? '').trim();
  confere(faixa.includes(FRASE_DO_SELECIONAR), `a barra diz "${FRASE_DO_SELECIONAR}" (${JSON.stringify(faixa)})`);

  // Caneta, toque, mouse e toque com "Desenhar com o dedo" ligado: arrastar move a vista, dentro da sala e em cima de uma parede.
  const casos = [
    ['pen', 'caneta', false],
    ['touch', 'toque', false],
    ['mouse', 'mouse', false],
    ['touch', 'toque com o dedo ligado', true],
  ];
  for (const [tipo, nome, dedo] of casos) {
    confere(await dedoComo(pagina, dedo), `(${nome}) "Desenhar com o dedo" ${dedo ? 'ligado' : 'desligado'}`);
    for (const [onde, mm] of [['dentro da sala', [-1000, -500]], ['em cima de uma parede', [1000, 1500]]]) {
      // Um arraste para cada lado: a sala não sai da folha.
      const px = onde === 'dentro da sala' ? 120 : -120;
      const cam = await camera(pagina);
      const [x, y] = naTela(cam, mm[0], mm[1]);
      const tinta = await arrasteSelecionar(pagina, tipo, 1, [x, y], px);
      const depois = await camera(pagina);
      confere(
        Math.abs(depois.e - cam.e - px) <= 1 && Math.abs(depois.a - cam.a) < 1e-9,
        `(${nome}, ${onde}) arrastar ${px} px move a câmera ${px} px e não muda a escala (e: ${cam.e.toFixed(1)} para ${depois.e.toFixed(1)}; a: ${cam.a} para ${depois.a})`,
      );
      confere(tinta === '', `(${nome}, ${onde}) durante o arraste não há tinta na folha (${JSON.stringify(tinta)})`);
    }
  }
  const depoisDeTudo = await exportarProjeto(pagina);
  confere(isDeepStrictEqual(depoisDeTudo, antes), 'depois dos arrastes, o projeto exportado é igual ao de antes');
  confere(((await avisoDaFolha(pagina)) ?? '').trim() === '', 'não há aviso na faixa');

  // Dois dedos se afastando: a escala aumenta.
  const escalaAntes = (await camera(pagina)).a;
  await pinçarParaFora(pagina);
  const escalaDepois = (await camera(pagina)).a;
  confere(escalaDepois > escalaAntes, `dois dedos se afastando aumentam a escala (${escalaAntes} para ${escalaDepois})`);

  // Tocar: a parede abre o painel da parede; a porta, o da porta; a cota, o da medida; o vazio fecha. A ferramenta segue Selecionar.
  await tocarMm(pagina, 1000, 1500);
  confere(await esperaPainel(pagina, PAINEL_DA_PAREDE, true), 'tocar na parede abre o painel da parede');
  confere(await selecionarLigada(pagina), 'com o painel da parede aberto, a ferramenta continua Selecionar');
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
  await pagina.waitForFunction(() => document.querySelector('.camada-da-passagem') === null, undefined, { timeout: 5_000 }); // a passagem da planta para a parede: um toque durante ela não conta
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 10_000 });
  confere(await selecionarLigada(pagina), 'depois de "Detalhar parede" e voltar, Selecionar continua ligada');
  await pagina.waitForFunction(() => document.querySelector('.camada-da-passagem') === null, undefined, { timeout: 5_000 }); // e a passagem de volta
  await tocarMm(pagina, 1000, 1500);
  confere(await esperaPainel(pagina, PAINEL_DA_PAREDE, true), 'de volta, tocar na parede abre o painel de novo');
  await tocarMm(pagina, 0, -800);
  confere(!(await esperaPainel(pagina, PAINEL_DA_PAREDE, false)), 'tocar no vazio fecha o painel da parede');

  await tocarMm(pagina, -1000, 1500);
  confere(await esperaPainel(pagina, PAINEL_DA_PORTA, true), 'tocar na porta abre o painel "Porta na parede"');
  confere(await selecionarLigada(pagina), 'com o painel da porta aberto, a ferramenta continua Selecionar');
  await tocarMm(pagina, 0, -800);
  confere(!(await esperaPainel(pagina, PAINEL_DA_PORTA, false)), 'tocar no vazio fecha o painel da porta');

  const cota = await cotaComValorAprox(pagina, 4000);
  confere(cota !== null, 'há uma cota de 4000 mm na folha');
  await tocarNaCota(pagina, cota);
  confere(await esperaPainel(pagina, PAINEL_DA_MEDIDA, true), 'tocar numa cota abre o "Corrigir medida"');
  confere(await selecionarLigada(pagina), 'com o painel da medida aberto, a ferramenta continua Selecionar');
  await tocarMm(pagina, 0, -800);
  confere(!(await esperaPainel(pagina, PAINEL_DA_MEDIDA, false)), 'tocar no vazio fecha o "Corrigir medida"');

  // Com o painel da medida, digitar um número e Aplicar muda a medida; a ferramenta continua Selecionar.
  await tocarNaCota(pagina, await cotaComValorAprox(pagina, 4000));
  await digitarNoTeclado(pagina, '3250');
  await aplicarMedida(pagina);
  confere((await valoresDasCotas(pagina)).includes('3250'), 'digitar 3250 e Aplicar muda a medida (a cota mostra 3250)');
  confere(await selecionarLigada(pagina), 'depois de Aplicar, a ferramenta continua Selecionar');

  // Voltar a Parede e arrastar com a caneta no vazio: cria uma parede.
  await ferramenta(pagina, 'Parede').click();
  const paredesAntes = contarParedes(await exportarProjeto(pagina));
  await tracar(pagina, [[-1000, -800], [1000, -800]], { tipo: 'pen', id: 4 });
  const paredesDepois = contarParedes(await exportarProjeto(pagina));
  confere(paredesDepois > paredesAntes, `com Parede de novo, a caneta no vazio cria parede (${paredesAntes} para ${paredesDepois})`);
});

await bloco('selecionar: folha vazia diz como desenhar (402x874)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Selecionar-vazio');
  await ferramenta(pagina, 'Selecionar').click();
  const dica = async () => ((await pagina.locator('p.dica-folha').innerText().catch(() => '')) ?? '').trim();
  confere((await dica()) === 'Para desenhar, toque em Parede.', `com Selecionar, a dica diz "Para desenhar, toque em Parede." (${JSON.stringify(await dica())})`);

  // Caneta e, depois, dedo com "Desenhar com o dedo" ligado: arrastar não cria parede, e a dica continua a mesma.
  const meio = await meioDaFolha(pagina);
  await enviar(pagina, [...arrastePx(1, 'pen', meio, [meio[0] + 150, meio[1]]), { t: 'pointerup', id: 1, tipo: 'pen', x: meio[0] + 150, y: meio[1] }]);
  confere(contarParedes(await exportarProjeto(pagina)) === 0, 'a caneta, com Selecionar, não cria parede');
  confere(await ligarDedoPeloMais(pagina), '"Desenhar com o dedo" fica ligado pelo Mais');
  await enviar(pagina, [...arrastePx(2, 'touch', meio, [meio[0] + 150, meio[1]]), { t: 'pointerup', id: 2, tipo: 'touch', x: meio[0] + 150, y: meio[1] }]);
  const paredesComDedo = contarParedes(await exportarProjeto(pagina));
  confere(paredesComDedo === 0, `o dedo, com Selecionar e o dedo ligado, não cria parede (paredes: ${paredesComDedo})`);
  confere((await dica()) === 'Para desenhar, toque em Parede.', 'com o dedo ligado, a dica com Selecionar não muda');

  // Com Parede, volta a dica de sempre, com a segunda linha.
  await ferramenta(pagina, 'Parede').click();
  const d = await dica();
  confere(
    d.includes('Desenhe as paredes com a caneta ou o dedo. Elas saem retas.') && d.includes('Arco na parede vira porta, retângulo vira janela, rabisco apaga.'),
    `com Parede, a dica volta com a segunda linha (${JSON.stringify(d)})`,
  );
}, { width: 402, height: 874 });

await bloco('selecionar: dedo desligado mostra a frase, sem "Ligar" (402x874)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Selecionar-sem-dedo');
  await abrirMais(pagina);
  const dedo = pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  if ((await dedo.getAttribute('aria-pressed')) !== 'false') await dedo.click();
  confere((await dedo.getAttribute('aria-pressed')) === 'false', '(402) "Desenhar com o dedo" fica desligado');
  await fecharMais(pagina);

  await ferramenta(pagina, 'Selecionar').click();
  const faixa = ((await pagina.locator('.opcoes-da-ferramenta').first().innerText().catch(() => '')) ?? '').trim();
  confere(faixa.includes(FRASE_DO_SELECIONAR), `com Selecionar e o dedo desligado, a barra diz a frase (${JSON.stringify(faixa)})`);
  confere((await pagina.getByRole('button', { name: 'Ligar desenhar com o dedo', exact: true }).count()) === 0, 'com Selecionar, não há "Ligar desenhar com o dedo"');

  await ferramenta(pagina, 'Parede').click();
  confere((await pagina.getByRole('button', { name: 'Ligar desenhar com o dedo', exact: true }).count()) === 1, 'com Parede, o "Ligar desenhar com o dedo" volta');
}, { width: 402, height: 874 });

await bloco('selecionar: só leitura avisa e move (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'So-leitura-selecionar');
  await salaComDivisoria(pagina, { divisoria: false });
  await pagina.getByRole('button', { name: /^Salvar/ }).click();
  await esperarRodape(pagina, 'Guardado só aqui');
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("So-leitura-selecionar")') })
    .getByRole('button', { name: /^Abrir$/ })
    .click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await outra.waitForSelector('svg.folha');
  await ferramenta(outra, 'Selecionar').click();

  const cam0 = await camera(outra);
  const meio = await meioDaFolha(outra);
  await enviar(outra, [...arrastePx(1, 'pen', meio, [meio[0] + 120, meio[1]]), { t: 'pointerup', id: 1, tipo: 'pen', x: meio[0] + 120, y: meio[1] }]);
  const cam1 = await camera(outra);
  confere(Math.abs(cam1.e - cam0.e - 120) <= 1, `(só leitura) a caneta, com Selecionar, move a câmera 120 px (e: ${cam0.e} para ${cam1.e})`);
  confere(!((await avisoDaFolha(outra)) ?? '').includes('só leitura'), '(só leitura) arrastar com a caneta não mostra o aviso');

  await tocarMm(outra, 1000, 1500);
  confere(await esperarAvisoDaFolha(outra, 'só leitura'), '(só leitura) tocar numa parede mostra o aviso de só leitura');
  await outra.close();
}, { width: 1180, height: 820 });

await bloco('T1 apagar por toque', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar');
  await salaComDivisoria(pagina, { divisoria: true });
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 2000, -800);
  await pagina.waitForSelector('section[aria-label="Janela na parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Janela na parede"]', { state: 'detached', timeout: 5_000 });
  await ferramenta(pagina, 'Apagar').click();
  // Parede com abertura: pergunta antes, e "Cancelar" não muda nada. Toca longe das cotas, que ficam
  // por dentro da parede. Trocar de aba (contagem, exportar) zera a ferramenta: escolhe Apagar de novo.
  const contagemAntes = await contagem(pagina);
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, 2000, 800);
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 }).catch(() => {});
  const frases = await pagina.$$eval('section[aria-label="Confirmar apagar"] .painel-frase', (els) => els.map((e) => e.textContent));
  confere(frases.includes('1 abertura sai junto.'), `(g) apagar a parede com abertura pergunta antes (${JSON.stringify(frases)})`);
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  const naoApagou = JSON.stringify(await contagem(pagina)) === JSON.stringify(contagemAntes);
  confere(naoApagou, '(g) cancelar o apagar não muda nada');
  // Abertura: apaga direto, sem pergunta (a ferramenta continua em Apagar).
  const aberturasAntes = Object.keys((await exportarProjeto(pagina)).aberturas).length;
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, 2000, -800);
  await pagina.waitForTimeout(300);
  confere((await pagina.locator('section[aria-label="Confirmar apagar"]').count()) === 0, '(g) apagar a abertura não pergunta');
  const aberturasDepois = Object.keys((await exportarProjeto(pagina)).aberturas).length;
  confere(aberturasDepois === aberturasAntes - 1, `(g) apagar a abertura é direto (${aberturasAntes} -> ${aberturasDepois})`);
  // Divisória: junta os dois cômodos e pergunta antes.
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, 0, -800);
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 }).catch(() => {});
  const frasesDivisoria = await pagina.$$eval('section[aria-label="Confirmar apagar"] .painel-frase', (els) => els.map((e) => e.textContent));
  confere(frasesDivisoria.some((f) => /^O Cômodo \d+ deixa de existir\.$/.test(f)) && frasesDivisoria.some((f) => /^O Cômodo \d+ passa a ocupar o espaço\.$/.test(f)), `(g) apagar a divisória diz quais cômodos saem e quais crescem (${JSON.stringify(frasesDivisoria)})`);
  await capturar(pagina, 'croqui-apagar-perguntando.png');
  await pagina.getByRole('button', { name: 'Apagar', exact: true }).click();
  const c = await contagem(pagina);
  confere(c.comodos === 1, `(g) apagar a divisória junta os dois cômodos (${c.comodos})`);
});

await bloco('T1 desfazer e refazer: um passo por ação', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passos');
  await salaComDivisoria(pagina, { divisoria: false });
  const original = await valoresDasCotas(pagina);
  await abrirCota(pagina, original[0]);
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  const corrigida = await valoresDasCotas(pagina);
  confere(corrigida.includes('3250'), '(h) a correção aparece');
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  confere(JSON.stringify(await valoresDasCotas(pagina)) === JSON.stringify(original), '(h) um Desfazer volta a medida inteira');
  await pagina.getByRole('button', { name: /^Refazer/ }).click();
  confere(JSON.stringify(await valoresDasCotas(pagina)) === JSON.stringify(corrigida), '(h) um Refazer traz a correção de volta');
});

await bloco('T1 só leitura', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'So-leitura-5b');
  await salaComDivisoria(pagina, { divisoria: false });
  await pagina.getByRole('button', { name: 'Salvar', exact: false }).first().click().catch(() => {});
  await esperarRodape(pagina, 'Guardado só aqui').catch(() => {});
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("So-leitura-5b")') }).getByRole('button', { name: /^Abrir$/ }).click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await outra.waitForSelector('svg.folha');
  await outra.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const [valor] = await valoresDasCotas(outra);
  const ponto = await centroDaCota(outra, valor);
  await tocarPx(outra, ponto[0], ponto[1]);
  confere((await outra.locator('section[aria-label="Corrigir medida"]').count()) === 0, '(i) tocar numa cota só lê: nenhum painel abre');
  confere(await esperarAvisoDaFolha(outra, 'só leitura'), '(i) o toque mostra o aviso de só leitura');
  await outra.close();
});

await bloco('T1 teclado físico', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Teclado');
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  for (const tecla of ['3', '2', '5', '0', 'Enter']) await pagina.keyboard.press(tecla);
  await fecharProximaMedida(pagina);
  confere((await valoresDasCotas(pagina)).includes('3250'), '(j) digitar 3250 e Enter aplica pelo teclado físico');
  const [outra] = await valoresDasCotas(pagina);
  await abrirCota(pagina, outra);
  await pagina.keyboard.press('9');
  await pagina.keyboard.press('Escape');
  confere((await pagina.locator('section[aria-label="Corrigir medida"]').count()) === 0, '(j) Esc fecha o painel sem aplicar');
});

await bloco('T1 layout nas duas orientações', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout');
  await salaComDivisoria(pagina, { divisoria: true });
  const conferir = async (rotulo) => {
    const lado = await pagina.$$eval('.barra-do-lado button', (els) => els.map((e) => e.getBoundingClientRect().toJSON()));
    const pe = await pagina.$$eval('.barra-do-pe button, .barra-do-pe select', (els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().top))).size);
    const janela = pagina.viewportSize();
    const vertical = await pagina.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight);
    const folha = await pagina.locator('svg.folha').boundingBox();
    const sem = await pagina.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
    confere(lado.length === 7, `(k) ${rotulo}: a barra do lado tem 7 botões (${lado.length})`);
    confere(new Set(lado.map((r) => Math.round(r.top))).size === lado.length && new Set(lado.map((r) => Math.round(r.width))).size === 1, `(k) ${rotulo}: os botões da barra do lado estão um embaixo do outro, com a mesma largura`);
    confere(lado.every((r) => r.left >= 0 && r.top >= 0 && r.right <= janela.width && r.bottom <= janela.height), `(k) ${rotulo}: os botões da barra do lado estão dentro da janela`);
    confere(pe === 1, `(k) ${rotulo}: os botões da barra do pé ficam numa linha só (${pe})`);
    confere(vertical, `(k) ${rotulo}: a página não rola na vertical`);
    confere(folha && folha.height >= 480, `(k) ${rotulo}: a folha tem 480 px ou mais (${folha?.height.toFixed(0)})`);
    confere(sem, `(k) ${rotulo}: sem rolagem lateral`);
  };
  await pagina.setViewportSize({ width: 1180, height: 820 });
  await pagina.waitForTimeout(300);
  await conferir('1180 x 820');
  await pagina.setViewportSize({ width: 820, height: 1180 });
  await pagina.waitForTimeout(300);
  await conferir('820 x 1180 (em pé)');
  await capturar(pagina, 'croqui-em-pe.png');
});

// Espessura e altura da parede nova em dois botões (C1): cada um abre o seu painel, e a escolha vira o nome do botão.
await bloco('T1 espessura e altura da parede nova em dois botões', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Espessura-altura');
  const nomesDosBotoes = () => pagina.$$eval('.croqui-barra button', (els) => els.map((e) => e.getAttribute('aria-label') ?? e.textContent.trim()));
  const painelEspessura = 'section[aria-label="Espessura da parede nova (mm)"]';
  const painelAltura = 'section[aria-label="Altura da parede nova (mm)"]';
  const semBotaoDeParede = (nomes) => !nomes.some((t) => /^Parede \d/.test(t));

  const inicio = await nomesDosBotoes();
  confere(inicio.includes('Espessura 150') && inicio.includes('Altura do nível'), `(C1) a barra mostra "Espessura 150" e "Altura do nível" (${JSON.stringify(inicio)})`);
  confere(semBotaoDeParede(inicio), `(C1) nenhum botão "Parede" com número na barra (${JSON.stringify(inicio)})`);
  const alturasDosBotoes = await pagina.$$eval('.croqui-barra .botao-medida', (els) => els.map((e) => Math.round(e.getBoundingClientRect().height)));
  confere(alturasDosBotoes.length === 2 && alturasDosBotoes.every((h) => h === 44), `(C1) os dois botões de espessura e altura têm 44 px de altura (${JSON.stringify(alturasDosBotoes)})`);

  // Abre a espessura e toca 100: o botão vira "Espessura 100", e o painel continua aberto.
  await pagina.getByRole('button', { name: 'Espessura 150', exact: true }).click();
  await pagina.waitForSelector(painelEspessura, { timeout: 5_000 });
  await pagina.locator(painelEspessura).getByRole('button', { name: '100', exact: true }).click();
  confere((await pagina.getByRole('button', { name: 'Espessura 100', exact: true }).count()) === 1, '(C1) tocar 100 faz o botão virar "Espessura 100"');
  confere((await pagina.locator(painelEspessura).count()) === 1, '(C1) tocar numa espessura deixa o painel aberto');

  // Com a espessura aberta, abre a altura: só um painel na tela, e é o da altura. Toca 2600.
  await pagina.getByRole('button', { name: 'Altura do nível', exact: true }).click();
  await pagina.waitForSelector(painelAltura, { timeout: 5_000 });
  confere((await pagina.locator(painelEspessura).count()) === 0, '(C1) abrir a altura fecha o painel da espessura');
  await pagina.locator(painelAltura).getByRole('button', { name: '2600', exact: true }).click();
  confere((await pagina.getByRole('button', { name: 'Altura 2600', exact: true }).count()) === 1, '(C1) tocar 2600 faz o botão virar "Altura 2600"');
  await pagina.locator(painelAltura).getByRole('button', { name: 'Fechar', exact: true }).click();
  await pagina.waitForSelector(painelAltura, { state: 'detached', timeout: 5_000 });

  // Uma parede desenhada com a espessura 100 e a altura 2600.
  const antes = await exportarProjeto(pagina);
  await tracar(pagina, [[-1000, -1000], [-1000, -200]]);
  await pagina.waitForTimeout(400);
  const depois = await exportarProjeto(pagina);
  const novas = paredesNovas(antes, depois);
  confere(novas.length === 1, `(C1) o traço criou uma parede (${novas.length})`);
  if (novas.length === 1) {
    const parede = depois.paredes[novas[0]];
    confere(parede.espessura === 100, `(C1) a parede sai com espessura 100 (${parede.espessura})`);
    confere(parede.altura === 2600, `(C1) a parede sai com altura 2600 (${parede.altura})`);
  }

  // Altura de volta a "A do nível" (o padrão), com a parede feita: "Salvar alterações" fica na barra.
  await pagina.getByRole('button', { name: 'Altura 2600', exact: true }).click();
  await pagina.waitForSelector(painelAltura, { timeout: 5_000 });
  await pagina.locator(painelAltura).getByRole('button', { name: 'A do nível', exact: true }).click();
  await pagina.locator(painelAltura).getByRole('button', { name: 'Fechar', exact: true }).click();
  await pagina.waitForSelector(painelAltura, { state: 'detached', timeout: 5_000 });
  confere((await pagina.getByRole('button', { name: 'Altura do nível', exact: true }).count()) === 1, '(C1) tocar "A do nível" faz o botão voltar a "Altura do nível"');
  confere((await pagina.getByRole('button', { name: /Salvar alterações/ }).count()) === 1, '(C1) com a parede feita, "Salvar alterações" está na barra');

  // Celular em pé (402 x 874): os dois botões aparecem, a barra tem até 140 px (3 linhas de 44 e 2 vãos de 4)
  // e a página não tem rolagem lateral.
  await pagina.setViewportSize({ width: 402, height: 874 });
  await pagina.waitForTimeout(300);
  const nomes = await nomesDosBotoes();
  confere(nomes.includes('Espessura 100') && nomes.includes('Altura do nível'), `(C1) 402 x 874: os botões com a escolha continuam na barra (${JSON.stringify(nomes)})`);
  confere(semBotaoDeParede(nomes), '(C1) 402 x 874: nenhum botão "Parede" com número na barra');
  confere(await pagina.getByRole('button', { name: 'Espessura 100', exact: true }).isVisible(), '(C1) 402 x 874: o botão da espessura está visível');
  confere(await pagina.getByRole('button', { name: 'Altura do nível', exact: true }).isVisible(), '(C1) 402 x 874: o botão da altura está visível');
  const alturaDaBarra = await pagina.evaluate(() => Math.round(document.querySelector('.croqui-barra').getBoundingClientRect().height));
  confere(alturaDaBarra <= 140, `(C1) 402 x 874, com "Salvar alterações": a barra tem até 140 px (${alturaDaBarra} px)`);
  const semRolagemLateral = await pagina.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
  confere(semRolagemLateral, '(C1) 402 x 874: sem rolagem lateral');
  const alturaDaFolha = await pagina.evaluate(() => Math.round(document.querySelector('svg.folha').getBoundingClientRect().height));
  confere(alturaDaFolha > 550, `(C1) 402 x 874: o desenho (svg.folha) tem mais de 550 px de altura (${alturaDaFolha} px)`);
});

await bloco('T1 sala em L salva e reaberta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Sala-em-L');
  const L = [
    [0, 0],
    [4000, 0],
    [4000, 2000],
    [2000, 2000],
    [2000, 3000],
    [0, 3000],
    [0, 0],
  ];
  await tracar(pagina, L);
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 1000, 0);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 0, 2500);
  await pagina.waitForSelector('section[aria-label="Janela na parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  await ferramenta(pagina, 'Parede').click();
  const [primeira, segunda] = await valoresDasCotas(pagina).then((v) => [v[0], v[1]]);
  await abrirCota(pagina, primeira);
  await digitarNoTeclado(pagina, String(Number(primeira) - 300));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  await abrirCota(pagina, segunda);
  await digitarNoTeclado(pagina, String(Number(segunda) - 200));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  const antes = await valoresDasCotas(pagina);
  await capturar(pagina, 'croqui-l-pronta.png');
  await pagina.getByRole('button', { name: /^Salvar/ }).click();
  await esperarRodape(pagina, 'Guardado só aqui');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("Sala-em-L")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const depois = await valoresDasCotas(pagina);
  confere(JSON.stringify(depois) === JSON.stringify(antes), `(l) as cotas corrigidas continuam depois de salvar e reabrir (${JSON.stringify(depois)})`);
  const projeto = await exportarProjeto(pagina);
  const comodo = Object.values(projeto.comodos)[0];
  const cantos = cossenosDosCantos(comodo).map((c) => Math.abs(c));
  confere(cantos.every((c) => c < 1e-6), `(l) os cantos da L são de 90 graus exatos no arquivo (máx. cosseno ${Math.max(...cantos).toExponential(2)})`);
  confere(Object.keys(projeto.aberturas).length === 2, `(l) a porta e a janela continuam (${Object.keys(projeto.aberturas).length})`);
});


// ---------------------------------------------------------------------------------------------------------------
// Correções 1 do PR 5b (correcoes-pr5b.md): blocos "C1 ...". B1 (conferir), 1 a 13, e o visual (a) a (h).
const TRAVA_VENCIDA = await readFile(join(AQUI, 'dados', 'trava-vencida.axarq'));

// Todas as cotas da folha com o centro (px da página) e o valor lido. A trilha da obra tem um tremor pequeno,
// então os valores não são exatos: as cotas se escolhem pela posição (a mais à esquerda, em cima...) ou pelo valor
// aproximado (`valorAprox` com tolerância em mm).
async function cotasNaFolha(pagina) {
  return pagina.$$eval('g.cotas g.cota text.cota-valor', (els) => els.map((e) => {
    const r = e.getBoundingClientRect();
    const numero = Number(e.textContent.replace(/[^0-9.,-]/g, '').replace(',', '.'));
    return { t: e.textContent, v: numero, x: r.x + r.width / 2, y: r.y + r.height / 2 };
  }));
}

// A cota mais à esquerda, à direita, em cima ou embaixo.
async function cotaNoLado(pagina, lado) {
  const cotas = await cotasNaFolha(pagina);
  if (cotas.length === 0) throw new Error('nenhuma cota na folha');
  const criterio = { esq: (a, b) => a.x <= b.x, dir: (a, b) => a.x >= b.x, cima: (a, b) => a.y <= b.y, baixo: (a, b) => a.y >= b.y }[lado];
  return cotas.reduce((a, b) => (criterio(a, b) ? a : b));
}

// A cota cujo valor fica a até `tolerancia` mm do alvo (a mais próxima), ou null.
async function cotaComValorAprox(pagina, alvo, tolerancia = 60) {
  const cotas = (await cotasNaFolha(pagina)).filter((c) => Math.abs(c.v - alvo) <= tolerancia);
  return cotas.length ? cotas.reduce((a, b) => (Math.abs(a.v - alvo) <= Math.abs(b.v - alvo) ? a : b)) : null;
}

async function tocarNaCota(pagina, cota) {
  await tocarPx(pagina, cota.x, cota.y);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
}

await bloco('C1 conferir abre a explicação (B1)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('trava-vencida.axarq', TRAVA_VENCIDA)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  const nomesNaLista = await pagina.$$eval('article.projeto h3', (hs) => hs.map((h) => h.textContent.trim()));
  confere(nomesNaLista.includes('trava-vencida'), `B1: o arquivo de trava vencida aparece na lista (${JSON.stringify(nomesNaLista)})`);
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("trava-vencida")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForTimeout(500);
  await pagina.waitForSelector('g.cotas g.cota.cota-conferir', { timeout: 10_000 });
  const cota = await pagina.locator('g.cotas g.cota.cota-conferir text.cota-valor').first().boundingBox();
  await tocarPx(pagina, cota.x + cota.width / 2, cota.y + cota.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  const explicacao = await pagina.locator('section[aria-label="Corrigir medida"] .painel-aviso').innerText().catch(() => '');
  confere(explicacao.includes('A parede mudou depois que esta medida foi travada'), `B1: a cota de conferir abre o painel com a explicação (${JSON.stringify(explicacao)})`);
  const botoes = await pagina.$$eval('section[aria-label="Corrigir medida"] .painel-rodape button', (els) => els.map((e) => e.textContent));
  confere(JSON.stringify(botoes) === JSON.stringify(['Destravar', 'Fechar']), `B1: o painel de conferir só tem Destravar e Fechar (${JSON.stringify(botoes)})`);
  confere((await pagina.locator('section[aria-label="Corrigir medida"] input').count()) === 0, 'B1: sem campo nem teclado numa cota que não se corrige');
  await capturar(pagina, 'croqui-conferir.png');
  await pagina.getByRole('button', { name: 'Destravar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('g.cotas g.cota.cota-conferir').count()) === 0, 'B1: Destravar tira a trava que não casa');
});

await bloco('C1 painel do lado oposto e cota em edição (2)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Lado');
  await salaComDivisoria(pagina, { divisoria: false });
  const direita = await cotaNoLado(pagina, 'dir');
  await tocarNaCota(pagina, direita);
  const painel = pagina.locator('section[aria-label="Corrigir medida"]');
  confere(await painel.evaluate((el) => el.classList.contains('painel-esquerda')), '(2) cota na metade direita: o painel vai à esquerda');
  const pb = await painel.boundingBox();
  const dentro = direita.x >= pb.x && direita.x <= pb.x + pb.width && direita.y >= pb.y && direita.y <= pb.y + pb.height;
  confere(!dentro, '(2) o painel não cobre a cota que ele edita');
  confere((await pagina.locator('g.cota.cota-edicao').count()) === 1, '(2) a cota em edição sai destacada');
  const cor = await pagina.$eval('g.cota.cota-edicao .cota-valor', (e) => getComputedStyle(e).fill);
  confere(cor === 'rgb(7, 122, 112)', `(2) texto da cota em edição em #077a70 (${cor})`);
  const grossura = await pagina.$eval('g.cota.cota-edicao .cota-linha', (e) => getComputedStyle(e).strokeWidth);
  confere(grossura === '2.5px', `(2) linha da cota em edição com 2,5 px (${grossura})`);
  await capturar(pagina, 'croqui-painel-medida.png');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  const esquerda = await cotaNoLado(pagina, 'esq');
  await tocarNaCota(pagina, esquerda);
  confere(!(await painel.evaluate((el) => el.classList.contains('painel-esquerda'))), '(2) cota na metade esquerda: o painel fica à direita');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
});

await bloco('C1 Enter com foco num botão (4)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Enter');
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).focus();
  await pagina.keyboard.press('Enter');
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
  const depois = await valoresDasCotas(pagina);
  confere(depois.includes(valor) && !depois.includes('3250'), `(4) Enter com o foco em Cancelar age no botão e não aplica 3250 (${JSON.stringify(depois)})`);
  await abrirCota(pagina, valor);
  const antes = await pagina.locator('.painel-novo').innerText();
  await pagina.keyboard.press('Control+7');
  confere((await pagina.locator('.painel-novo').innerText()) === antes, '(4) Ctrl+7 não digita na medida');
  await pagina.keyboard.press('Escape');
});

await bloco('C1 rodapé fixo e rolagem do miolo (5)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Rodape');
  await pagina.addStyleTag({ content: '.painel-miolo { max-height: 60px !important; }' });
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  const estrutura = await pagina.$eval('section[aria-label="Corrigir medida"]', (el) => ({
    miolo: !!el.querySelector(':scope > .painel-miolo'),
    rodape: !!el.querySelector(':scope > .painel-rodape'),
  }));
  confere(estrutura.miolo && estrutura.rodape, '(5) o miolo e o rodapé são irmãos (o miolo rola, o rodapé fica)');
  await pagina.$eval('.painel-miolo', (el) => { el.scrollTop = 30; });
  await pagina.waitForTimeout(150);
  await pagina.keyboard.press('1');
  await pagina.waitForTimeout(200);
  const rolagem = await pagina.$eval('.painel-miolo', (el) => el.scrollTop);
  confere(rolagem >= 25, `(5) a rolagem não volta ao topo a cada tecla (${rolagem})`);
  const aplicar = await pagina.getByRole('button', { name: 'Aplicar', exact: true }).boundingBox();
  const folha = await pagina.locator('svg.folha').boundingBox();
  confere(aplicar !== null && aplicar.y + aplicar.height <= folha.y + folha.height, '(5) o Aplicar fica à vista, dentro da folha');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
});

await bloco('C1 erro zera ao digitar, e o painel em pé (6)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Erro');
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  await pagina.getByRole('button', { name: 'Limpar', exact: true }).click();
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"] [role=alert]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Corrigir medida"] [role=alert]').count()) === 1, '(6) pedir sem valor mostra o erro no painel');
  await capturar(pagina, 'croqui-painel-medida-erro.png');
  await pagina.setViewportSize({ width: 820, height: 1180 });
  await pagina.waitForTimeout(300);
  await capturar(pagina, 'croqui-painel-medida-erro-em-pe.png');
  const caixa = await pagina.locator('section[aria-label="Corrigir medida"]').boundingBox();
  const folhaEmPe = await pagina.locator('svg.folha').boundingBox();
  confere(caixa !== null && caixa.y + caixa.height <= folhaEmPe.y + folhaEmPe.height + 1, '(6) em pé, o painel com erro cabe na folha');
  await pagina.getByRole('button', { name: '5', exact: true }).click();
  confere((await pagina.locator('section[aria-label="Corrigir medida"] [role=alert]').count()) === 0, '(6) digitar zera o erro');
});

await bloco('C1 apagar e desfazer não muda a origem da parede (7) e os rótulos (3)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Origem');
  await salaComDivisoria(pagina, { divisoria: true });
  const antes = await exportarProjeto(pagina);
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, 0, -800);
  // A divisória que não afeta abertura, móvel nem cômodo sai direto (sem pergunta); se perguntar, confirma.
  const pergunta = await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 1_500 }).catch(() => null);
  if (pergunta) await pagina.getByRole('button', { name: 'Apagar', exact: true }).click();
  await pagina.waitForTimeout(300);
  const depois = await exportarProjeto(pagina);
  confere(Object.keys(depois.paredes).length === Object.keys(antes.paredes).length - 1, `(7) a divisória sai do projeto (${Object.keys(antes.paredes).length} -> ${Object.keys(depois.paredes).length} paredes)`);
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.waitForTimeout(200);
  confere(Object.keys((await exportarProjeto(pagina)).paredes).length === Object.keys(antes.paredes).length, '(7) desfazer traz a divisória de volta');
  const esquerda = await cotaNoLado(pagina, 'esq');
  await tocarNaCota(pagina, esquerda);
  await digitarNoTeclado(pagina, String(Math.round(esquerda.v) + 200));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(300);
  confere((await pagina.locator('.painel-pergunta').count()) === 0, '(7) depois de apagar e desfazer a parede é do croqui: a correção não pergunta');
  confere((await valoresDasCotas(pagina)).includes(String(Math.round(esquerda.v) + 200)), '(7) a medida corrigida aparece');
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -2000, 0);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(3) abrir a porta mostra o painel dela');
  const apagarPorta = await pagina.getByRole('button', { name: 'Apagar porta', exact: true }).count();
  confere(apagarPorta === 1, '(3) o botão diz "Apagar porta"');
  const teclaApagar = await pagina.getByRole('button', { name: 'Apagar dígito', exact: true }).count();
  confere(teclaApagar === 1, '(3) a tecla ⌫ tem o nome "Apagar dígito"');
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
});

await bloco('C1 apagar parede com porta pergunta, e Cancelar não muda (d, g)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Pergunta');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -2000, 0);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  const antes = await exportarProjeto(pagina);
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, -2000, 900);
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 });
  const titulo = await pagina.locator('section[aria-label="Confirmar apagar"] .painel-titulo').innerText();
  confere(titulo === 'Apagar esta parede?', `(g) parede com porta pergunta "Apagar esta parede?" (${titulo})`);
  const estilo = await pagina.$eval('section[aria-label="Confirmar apagar"] .botao-perigo', (e) => [getComputedStyle(e).backgroundColor, getComputedStyle(e).color]);
  confere(JSON.stringify(estilo) === JSON.stringify(['rgb(155, 44, 44)', 'rgb(255, 255, 255)']), `(d) botão Apagar em #9b2c2c com texto branco (${JSON.stringify(estilo)})`);
  const bordaApagar = await pagina.$eval('section[aria-label="Confirmar apagar"] .botao-perigo', (e) => getComputedStyle(e).borderTopStyle);
  confere(bordaApagar === 'none', `(d) botão Apagar vermelho sem borda do navegador (${bordaApagar})`);
  await capturar(pagina, 'croqui-apagar-perguntando.png');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  await pagina.waitForTimeout(200);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '(g) Cancelar não muda o projeto');
});

await bloco('C1 virar a porta mantém o que foi digitado (8)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Virar');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -2000, 0);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  const antes = await exportarProjeto(pagina);
  await ferramenta(pagina, 'Parede').click();
  await tocarMm(pagina, -2000, 0);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  await digitarNoTeclado(pagina, '900');
  await pagina.getByRole('button', { name: 'Trocar dobradiça', exact: true }).click();
  await pagina.waitForTimeout(200);
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(8) virar a porta deixa o painel aberto');
  const largura = await pagina.$eval('section[aria-label="Porta na parede"] .campo-medida strong', (e) => e.textContent);
  confere(largura === '900', `(8) os 900 digitados continuam no painel (${largura})`);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
  const depois = await exportarProjeto(pagina);
  const porta = Object.values(depois.aberturas)[0];
  confere(porta && porta.largura === 900, `(8) 900 gravado na porta (${porta?.largura})`);
  confere(!isDeepStrictEqual(Object.values(antes.aberturas)[0], porta), '(8) a porta foi virada (o que mudou além da largura)');
});

await bloco('C1 destaque numerado e limpo ao desfazer (9)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Destaque');
  await salaComDivisoria(pagina, { divisoria: false });
  const embaixo = await cotaNoLado(pagina, 'baixo');
  await tocarNaCota(pagina, embaixo);
  await digitarNoTeclado(pagina, String(Math.round(embaixo.v) + 200));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('g.cota.cota-destacada', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('g.cota.cota-destacada').count()) >= 1, '(9) as outras medidas que mudaram ficam destacadas');
  const faixa = await avisoDaFolha(pagina);
  confere(faixa !== null && faixa.includes('Também mudou:'), `(9) a faixa diz o que mais mudou (${JSON.stringify(faixa)})`);
  await pagina.waitForFunction(() => document.querySelectorAll('g.cota.cota-destacada').length === 0, null, { timeout: 9_000 }).catch(() => {});
  confere((await pagina.locator('g.cota.cota-destacada').count()) === 0, '(9) o destaque some em 6 s');
  const outra = await cotaNoLado(pagina, 'cima');
  await tocarNaCota(pagina, outra);
  await digitarNoTeclado(pagina, String(Math.round(outra.v) + 100));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('g.cota.cota-destacada', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.waitForTimeout(200);
  confere((await pagina.locator('g.cota.cota-destacada').count()) === 0, '(9) desfazer limpa o destaque');
});

await bloco('C1 obra do desktop sem nível e sem traço (10)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', OBRA_BYTES)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await capturar(pagina, 'croqui-obra-sem-traco.png');
  const antes = await exportarProjeto(pagina);
  confere(semNivel(antes), '(10) a obra do desktop não tem nível');
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  const atual = Number(valor.replace(/\s.*$/, '').replace(',', '.'));
  await digitarNoTeclado(pagina, String(atual + 200));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  if ((await pagina.locator('.painel-pergunta').count()) > 0) {
    await pagina.getByRole('button', { name: 'Aplicar assim mesmo', exact: true }).click();
  }
  await fecharProximaMedida(pagina);
  const depois = await exportarProjeto(pagina);
  confere(!isDeepStrictEqual(antes, depois), '(10) a correção grava na obra sem nível');
  confere(semNivel(depois), '(10) o exportado não ganha nível novo');
  // Parede sem abertura, escolhida pelo arquivo (a primeira que não tem abertura nenhuma).
  const comAbertura = new Set(Object.values(depois.aberturas ?? {}).map((a) => a.parede));
  const livre = Object.entries(depois.paredes).find(([id]) => !comAbertura.has(id));
  confere(livre !== undefined, '(10) há parede sem abertura no arquivo');
  if (!livre) return;
  const parede = livre[1];
  const meio = { x: (parede.inicio.x + parede.fim.x) / 2, y: (parede.inicio.y + parede.fim.y) / 2 };
  const aberturasAntes = contarAberturas(depois);
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, meio.x, meio.y);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(10) tocar na parede sem abertura abre o painel da porta');
  const comPorta = await exportarProjeto(pagina);
  confere(contarAberturas(comPorta) === aberturasAntes + 1, `(10) a porta soma uma abertura (${aberturasAntes} -> ${contarAberturas(comPorta)})`);
  confere(semNivel(comPorta), '(10) com a porta, ainda sem nível novo');
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.waitForTimeout(200);
  const desfeito = await exportarProjeto(pagina);
  confere(contarAberturas(desfeito) === aberturasAntes, `(10) desfazer a porta volta a contagem (${contarAberturas(desfeito)})`);
  confere(semNivel(desfeito), '(10) desfeita a porta, sem nível novo');
  // Apagar uma parede: se a pergunta aparece, confirma; a contagem cai uma e o desfazer a devolve.
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, meio.x, meio.y);
  await pagina.waitForTimeout(300);
  const confirma = pagina.locator('section[aria-label="Confirmar apagar"]');
  if ((await confirma.count()) === 1) await confirma.getByRole('button', { name: 'Apagar', exact: true }).click();
  await pagina.waitForTimeout(300);
  const apagado = await exportarProjeto(pagina);
  confere(contarParedes(apagado) === contarParedes(depois) - 1, `(10) apagar a parede tira uma (${contarParedes(depois)} -> ${contarParedes(apagado)})`);
  confere(semNivel(apagado), '(10) apagada a parede, sem nível novo');
  await ferramenta(pagina, 'Parede').click();
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.waitForTimeout(200);
  const volta = await exportarProjeto(pagina);
  confere(contarParedes(volta) === contarParedes(depois), `(10) desfazer o apagar volta a contagem (${contarParedes(volta)})`);
  confere(semNivel(volta), '(10) desfeito o apagar, sem nível novo');
});

await bloco('C1 a caixa de trava só aparece onde se pode travar (13)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Caixa');
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  confere((await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).count()) === 1, '(13) cota livre mostra a caixa "Travar esta medida"');
  confere((await pagina.getByRole('button', { name: 'Travar', exact: true }).count()) === 0, '(13) cota livre não tem o botão "Travar"');
  await digitarNoTeclado(pagina, valor);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await fecharProximaMedida(pagina);
  confere((await pagina.locator('g.cota.cota-travada').count()) >= 1, '(13) aplicar o mesmo valor com a caixa marcada trava a medida');
  confere(!(await esperarAvisoDaFolha(pagina, 'já é essa', 1_000)), '(13) sem "já é essa"');
  await abrirCota(pagina, valor);
  confere((await pagina.getByRole('button', { name: 'Destravar', exact: true }).count()) === 1, '(13) medida travada mostra "Destravar"');
  confere((await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).count()) === 0, '(13) medida travada não mostra a caixa');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  await tracar(pagina, [[5000, 0], [6500, 0]], { id: 3 });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const eixo = await cotaComValorAprox(pagina, 1500);
  confere(eixo !== null, '(13) há a cota de eixo de ~1500 mm para o teste de eixo');
  if (eixo !== null) {
    await tocarNaCota(pagina, eixo);
    confere((await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).count()) === 0, '(13) cota de eixo não mostra a caixa de trava');
    confere((await pagina.getByRole('button', { name: 'Travar', exact: true }).count()) === 0, '(13) cota de eixo não mostra "Travar"');
    await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  }
});

await bloco('C1 travada não muda na sala em L (c)', async (contexto, erros) => {
  // (c) no L de 4 x 3 m com o degrau (o `L` abaixo): a cota de 2007 é a horizontal em y = 2000, de x = 2000
  // a x = 4000 (não muda quando a esquerda muda); a de 997 é o degrau, a vertical em x = 2000, de y = 2000 a
  // y = 3000, que muda com a esquerda (+300 -> 1297). Três provas:
  //  A. trava a de 2007 e corrige a esquerda: a 2007 fica e a de 997 vai a cerca de 1297;
  //  A'. o mesmo sem trava: a correção leva a 2007 a 2307 e a de 997 fica (sem a trava, a 2007 muda);
  //  B. trava a de 997 e corrige a esquerda: a 997 fica, e a correção vai para a 2007 (2307), sem recusa.
  const L = [[0, 0], [4000, 0], [4000, 2000], [2000, 2000], [2000, 3000], [0, 3000], [0, 0]];
  const perto = (valores, alvo) => valores.some((v) => Math.abs(Number(v.replace(/\s.*$/, '').replace(',', '.')) - alvo) <= 15);
  const abrirL = async (pagina, nome) => {
    await novoProjeto(pagina, nome);
    await tracar(pagina, L);
    await ajustar(pagina);
    await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  };
  const travarCota = async (pagina, valor) => {
    const cota = await cotaComValorAprox(pagina, valor);
    confere(cota !== null, `(c) há a cota de ${valor}`);
    if (cota === null) return null;
    await tocarNaCota(pagina, cota);
    await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).check();
    await aplicarMedida(pagina);
    return cota;
  };
  const corrigirEsquerda = async (pagina) => {
    const esquerda = await cotaNoLado(pagina, 'esq');
    await tocarNaCota(pagina, esquerda);
    await digitarNoTeclado(pagina, String(Math.round(esquerda.v) + 300));
    await aplicarMedida(pagina);
    return esquerda;
  };

  // A: trava a 2007 e corrige a esquerda.
  let valor2007 = null;
  const pa = await paginaNova(contexto, erros);
  await abrirL(pa, 'L-A-trava');
  const pre = await valoresDasCotas(pa);
  console.log(`  (c) cotas antes: ${JSON.stringify(pre)}`);
  if (await travarCota(pa, 2007)) {
    confere((await pa.locator('g.cota.cota-travada').count()) === 1, '(c) a de 2007 ficou travada');
    // A cota mostra o valor que o traço deu (2005 hoje), não o 2007 do desenho: guarda o que ela mostra ao travar.
    const valorTravado = ((await pa.locator('g.cota.cota-travada text.cota-valor').first().textContent()) ?? '').trim();
    valor2007 = Number(valorTravado);
    await corrigirEsquerda(pa);
    const comTrava = await valoresDasCotas(pa);
    confere(comTrava.includes(valorTravado), `(c) A: a cota travada (${valorTravado}) fica (${JSON.stringify(comTrava)})`);
    confere(perto(comTrava, 1297), `(c) A: a de 997 vira cerca de 1297 (${JSON.stringify(comTrava)})`);
    await capturar(pa, 'croqui-l-travada.png');
  }

  // A': o mesmo passo sem trava: a 2007 é a que muda (vai a 2307), e a de 997 fica.
  const pc = await paginaNova(contexto, erros);
  await abrirL(pc, 'L-A-sem-trava');
  await corrigirEsquerda(pc);
  const semTrava = await valoresDasCotas(pc);
  confere(perto(semTrava, valor2007 + 300) && !semTrava.includes(String(valor2007)), `(c) A': sem a trava, a ${valor2007} muda para cerca de ${valor2007 + 300} (${JSON.stringify(semTrava)})`);
  confere(perto(semTrava, 997), `(c) A': sem a trava, a de 997 fica (${JSON.stringify(semTrava)})`);

  // B: trava a de 997 e faz a mesma correção da esquerda: a 997 fica, e a correção vai para a 2007.
  const pb = await paginaNova(contexto, erros);
  await abrirL(pb, 'L-B-trava-997');
  if (await travarCota(pb, 997)) {
    await corrigirEsquerda(pb);
    confere((await pb.locator('section[aria-label="Corrigir medida"] [role=alert]').count()) === 0, '(c) B: a correção não é recusada');
    const depoisB = await valoresDasCotas(pb);
    confere(perto(depoisB, 997) && !perto(depoisB, 1297), `(c) B: a de 997 travada não muda (${JSON.stringify(depoisB)})`);
    confere(perto(depoisB, valor2007 + 300), `(c) B: a correção vai para a de ${valor2007} (${JSON.stringify(depoisB)})`);
  }
});

await bloco('C4 em pé (820 x 1180): o painel abre do lado oposto ao traço, e a ajuda "Como desenhar" antes do rabisco não muda o lado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Parede-direita-pe');
  await salaComDivisoria(pagina, { divisoria: false });
  await tracar(pagina, arcoEntre([2000, -450], [2000, 450], 270, true));
  await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.');
  await fecharPainelDaAbertura(pagina);
  // Abrir e fechar a ajuda "Como desenhar" antes do rabisco não pode mudar de lado o painel.
  await abrirComoDesenhar(pagina);
  await pagina.locator('section[aria-label="Como desenhar"]').getByRole('button', { name: 'Fechar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Como desenhar"]', { state: 'detached', timeout: 5_000 });
  await tracar(pagina, rabisco([2000, -1000], [2000, -600], [1, 0], 300), { id: 2 });
  const painel = await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 }).then(
    () => pagina.locator('section[aria-label="Confirmar apagar"]').boundingBox(),
    () => null,
  );
  confere(painel !== null, '(C4 em pé) o rabisco na parede direita, com porta, pergunta antes de apagar');
  const [px] = naTela(await camera(pagina), 2000, -800);
  confere(painel !== null && painel.x + painel.width / 2 < px, `(C4 em pé) em 820 x 1180, o painel abre do lado oposto ao traço (painel de ${Math.round(painel?.x ?? 0)} a ${Math.round((painel?.x ?? 0) + (painel?.width ?? 0))}, traço em ${Math.round(px)})`);
}, { width: 820, height: 1180 });

await bloco('C1 sala a 45 graus e cômodo pequeno (12, telas)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Quarenta-e-cinco');
  const cos = Math.SQRT1_2;
  const girado = RETANGULO.map(([x, y]) => [Math.round(x * cos - y * cos), Math.round(x * cos + y * cos)]);
  await tracar(pagina, girado);
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const n = await pagina.locator('g.cotas g.cota').count();
  confere(n >= 2, `(12) a sala a 45 graus mostra cotas (${n})`);
  await capturar(pagina, 'croqui-45.png');
  await pagina.getByRole('button', { name: 'Desfazer', exact: false }).first().click().catch(() => {});
  await tracar(pagina, [[0, 0], [1000, 0], [1000, 800], [0, 800], [0, 0]]);
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await capturar(pagina, 'croqui-comodo-pequeno.png');
});

await bloco('C1 visual: botões, cotas e a planta (visual a, b, c, g, h)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Visual');
  await salaComDivisoria(pagina, { divisoria: false });
  const fonte = await pagina.$eval('g.cotas g.cota text.cota-valor', (e) => getComputedStyle(e).fontSize);
  confere(fonte === '17px', `(a) o valor da cota tem 17 px (${fonte})`);
  const dedo = await pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true }).innerText();
  confere(dedo.trim() === 'Dedo', `(g) o botão do dedo diz "Dedo" e tem o nome completo (${JSON.stringify(dedo)})`);
  const href = await pagina.$eval('image.planta-croqui', (e) => e.getAttribute('href'));
  const svg = decodeURIComponent(href);
  confere(!svg.includes('#00ffff') && !svg.includes('#0000ff'), '(b) a planta da folha não tem ciano nem azul puro');
  await ajustar(pagina);
  const dentro = await pagina.evaluate(() => {
    const f = document.querySelector('svg.folha').getBoundingClientRect();
    return [...document.querySelectorAll('g.cotas g.cota text.cota-valor')].every((e) => {
      const r = e.getBoundingClientRect();
      return r.left >= f.left && r.right <= f.right && r.top >= f.top && r.bottom <= f.bottom;
    });
  });
  confere(dentro, '(h) Ajustar deixa as cotas inteiras na folha');
  const cota = await cotaNoLado(pagina, 'dir');
  await tocarNaCota(pagina, cota);
  const gap = await pagina.$eval('section[aria-label="Corrigir medida"] .painel-acoes', (e) => getComputedStyle(e).columnGap);
  confere(gap === '8px', `(c) 8 px entre os botões do painel (${gap})`);
  const numero = await pagina.$eval('section[aria-label="Corrigir medida"] .numero-do-painel', (e) => [getComputedStyle(e).fontSize, getComputedStyle(e).fontWeight]);
  confere(JSON.stringify(numero) === JSON.stringify(['28px', '700']), `(a) o número do painel tem 28 px e peso 700 (${JSON.stringify(numero)})`);
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 0, -1500);
  await pagina.waitForSelector('section[aria-label="Janela na parede"]', { timeout: 5_000 }).catch(() => {});
  await capturar(pagina, 'croqui-janela.png');
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click().catch(() => {});
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 0);
  await pagina.waitForTimeout(200);
  const faixa = await pagina.$eval('.faixas-folha', (e) => getComputedStyle(e).left).catch(() => null);
  confere(faixa === '8px', `(f) a faixa de avisos fica à esquerda, com 8 px (${faixa})`);
});

await bloco('C1 projeto com dois níveis: seletor e as duas folhas (captura)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const DOIS = await readFile(join(AQUI, 'dados', 'dois-niveis.axarq'));
  await pagina.setInputFiles('input[type=file]', [arquivo('dois-niveis.axarq', DOIS)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("dois-niveis")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const seletor = pagina.locator('label.rotulo-campo select.campo');
  const opcoes = await seletor.locator('option').allInnerTexts();
  confere(opcoes.includes('Térreo') && opcoes.includes('Superior'), `(dois níveis) o seletor de nível lista os dois (${JSON.stringify(opcoes)})`);
  await capturar(pagina, 'croqui-dois-niveis-terreo.png');
  await seletor.selectOption({ label: 'Superior' });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  const valores = await valoresDasCotas(pagina);
  confere(valores.length >= 2 && !valores.some((v) => v.startsWith('4')), `(dois níveis) o Superior mostra só as cotas dele (${JSON.stringify(valores)})`);
  await capturar(pagina, 'croqui-dois-niveis-superior.png');
});

// Correção 2 do PR 5b (correcoes2-pr5b.md): blocos "C2 ...". D2 a D5 e S4 a S8. As capturas vão para
// AXIORDOS_CAPTURAS (a pasta telas-pr5b/ nesta rodada).

// Pinça de dois dedos no centro da folha: os dedos se afastam e a planta amplia.
async function ampliar(pagina) {
  const [mx, my] = await meioDaFolha(pagina);
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: mx - 40, y: my },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: mx + 40, y: my },
  ]);
  for (let i = 1; i <= 12; i++) {
    await enviar(pagina, [
      { t: 'pointermove', id: 1, tipo: 'touch', x: mx - 40 - i * 15, y: my },
      { t: 'pointermove', id: 2, tipo: 'touch', x: mx + 40 + i * 15, y: my },
    ]);
  }
  await enviar(pagina, [
    { t: 'pointerup', id: 2, tipo: 'touch', x: mx + 40 + 12 * 15, y: my },
    { t: 'pointerup', id: 1, tipo: 'touch', x: mx - 40 - 12 * 15, y: my },
  ]);
}

// Depois de "Aplicar" com a trava marcada, o app já abre a próxima medida (P0). Os blocos anteriores ao P0 conferem
// só a medida que corrigiram: fecham a próxima com "Cancelar". Pergunta ou erro no painel não é fechado aqui.
async function fecharProximaMedida(pagina) {
  await pagina.waitForTimeout(300);
  const painel = pagina.locator('section[aria-label="Corrigir medida"]');
  const aberto = (await painel.count()) > 0;
  const comErro = aberto && (await painel.locator('[role=alert]').count()) > 0;
  const perguntando = (await pagina.locator('.painel-pergunta').count()) > 0;
  if (aberto && !comErro && !perguntando) {
    await painel.getByRole('button', { name: 'Cancelar', exact: true }).click().catch(() => {});
  }
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
}

// Aplica o que está no painel de medida; se a previsão pergunta, confirma com "Aplicar assim mesmo".
async function aplicarMedida(pagina) {
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  if ((await pagina.locator('.painel-pergunta').count()) > 0) {
    await pagina.getByRole('button', { name: 'Aplicar assim mesmo', exact: true }).click();
  }
  await fecharProximaMedida(pagina);
  await pagina.waitForTimeout(300);
}

await bloco('C2 D2: porta na parede direita abre o painel à esquerda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Porta-direita');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  const cam = await camera(pagina);
  const [px, py] = naTela(cam, 2000, 0);
  const meioDaFolhaX = await pagina.evaluate(() => {
    const r = document.querySelector('svg.folha').getBoundingClientRect();
    return r.left + r.width / 2;
  });
  confere(px > meioDaFolhaX, `(D2) o toque fica na metade direita da folha (${px.toFixed(0)} > ${meioDaFolhaX.toFixed(0)})`);
  await tocarPx(pagina, px, py);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  const painel = pagina.locator('section[aria-label="Porta na parede"]');
  confere(await painel.evaluate((e) => e.classList.contains('painel-esquerda')), '(D2) porta na parede direita: o painel abre à esquerda');
  await capturar(pagina, 'c2-d2-porta-parede-direita.png');
});

await bloco('C2 D3: corrigir com a planta ampliada não mexe na câmera', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Zoom');
  await salaComDivisoria(pagina, { divisoria: false });
  await ampliar(pagina);
  await pagina.waitForTimeout(300);
  const planta = await pagina.evaluate(() => {
    const folha = document.querySelector('svg.folha').getBoundingClientRect();
    const paredes = document.querySelector('g.camera').getBoundingClientRect();
    return { folha: folha.width, planta: paredes.width };
  });
  confere(planta.planta > planta.folha, `(D3) a planta ampliada passa da folha (${planta.planta.toFixed(0)} > ${planta.folha.toFixed(0)})`);
  const antes = await transformacaoDaCamera(pagina);
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  const atual = Number(valor.replace(/\s.*$/, '').replace(',', '.'));
  await digitarNoTeclado(pagina, String(atual + 1000));
  // A próxima medida pode mexer na câmera (P0): aqui se mede só a correção, então a trava fica desmarcada.
  await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).uncheck();
  await aplicarMedida(pagina);
  const depois = await transformacaoDaCamera(pagina);
  confere((await valoresDasCotas(pagina)).includes(String(atual + 1000)), '(D3) a correção aplicou');
  confere(antes === depois, `(D3) com a planta ampliada, a câmera não muda (${antes} -> ${depois})`);
});

await bloco('C2 D3: a planta que cabia e deixou de caber reenquadra', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Reenquadra');
  await salaComDivisoria(pagina, { divisoria: false });
  const antes = await transformacaoDaCamera(pagina);
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  const atual = Number(valor.replace(/\s.*$/, '').replace(',', '.'));
  await digitarNoTeclado(pagina, String(atual + 6000));
  await aplicarMedida(pagina);
  const depois = await transformacaoDaCamera(pagina);
  confere(antes !== depois, `(D3) a planta que deixou de caber é reenquadrada (${antes} -> ${depois})`);
});

await bloco('C2 D4: a pergunta de apagar destaca o item', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar-destaca');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 2000, 0);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
  await ferramenta(pagina, 'Apagar').click();
  await tocarMm(pagina, 2000, 1000);
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 });
  const destacados = await pagina.$$eval('g.selecao polygon.item-selecionado', (ps) => ps.map((p) => p.getAttribute('points')));
  confere(destacados.length === 1, `(D4) a pergunta destaca o item (${destacados.length} destaque)`);
  const pontos = (destacados[0] ?? '').trim().split(/\s+/).map((par) => par.split(',').map(Number));
  const xs = pontos.map((p) => p[0]);
  const ys = pontos.map((p) => p[1]);
  const largura = Math.max(...xs) - Math.min(...xs);
  const altura = Math.max(...ys) - Math.min(...ys);
  confere(altura > largura * 2, `(D4) o destaque é a parede vertical, que é o que se apaga (${largura.toFixed(0)} x ${altura.toFixed(0)} px)`);
  await capturar(pagina, 'c2-d4-apagar-destaca.png');
});

await bloco('C2 D5: conferir diz "Medida travada"', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('trava-vencida.axarq', TRAVA_VENCIDA)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("trava-vencida")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cota-conferir', { timeout: 10_000 });
  const caixa = await pagina.locator('g.cota-conferir text.cota-valor').first().boundingBox();
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  const rotulo = await pagina.locator('section[aria-label="Corrigir medida"] p.painel-atual').innerText();
  confere(rotulo.startsWith('Medida travada:'), `(D5) o painel de conferir diz "Medida travada" (${JSON.stringify(rotulo)})`);
});

await bloco('C2 S6: campo vazio em cinza, valor recém-aberto em cinza', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Cinza');
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  const nova = pagina.locator('section[aria-label="Corrigir medida"] p.painel-novo strong');
  const estado = () => nova.evaluate((e) => ({ texto: e.textContent, cinza: e.classList.contains('painel-cinza') }));
  const aberto = await estado();
  confere(aberto.cinza && aberto.texto.startsWith(valor), `(S6) recém-aberto: o valor atual em cinza (${JSON.stringify(aberto)})`);
  await digitarNoTeclado(pagina, '4');
  const digitado = await estado();
  confere(!digitado.cinza && digitado.texto === '4 mm', `(S6) digitado: cor normal (${JSON.stringify(digitado)})`);
  await pagina.getByRole('button', { name: 'Limpar', exact: true }).click();
  const vazio = await estado();
  confere(vazio.cinza && vazio.texto === '– mm', `(S6) vazio: "–" em cinza (${JSON.stringify(vazio)})`);
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
});

await bloco('C2 S5: Salvar sem a borda do navegador e com a fonte da barra', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Salvar');
  await salaComDivisoria(pagina, { divisoria: false });
  // Um "Salvar" (o da barra do croqui, folha) e um "Exportar" (o do "Mais" da Planta, no tablet; o `.acoes-projeto`
  // de antes fica escondido). Cada um é comparado com um botão vizinho da mesma barra: a borda sai, e a fonte é a da vizinha.
  const estilos = await pagina.evaluate(() => {
    const salvar = document.querySelector('header.barra-celular .botao-salvar');
    const nome = document.querySelector('header.barra-celular .nome-do-projeto');
    const folha = salvar && nome
      ? { borda: getComputedStyle(salvar).borderTopColor, fonte: getComputedStyle(salvar).fontFamily, tamanho: getComputedStyle(salvar).fontSize, fonteVizinha: getComputedStyle(nome).fontFamily, tamanhoVizinha: getComputedStyle(nome).fontSize, vizinha: nome.textContent.trim() }
      : { faltou: true };
    return { folha };
  });
  // Antes: `.acoes-projeto` (Salvar e o vizinho). Agora: o "Exportar" e o "Renomear" dentro do "Mais" da Planta.
  await clicarAba(pagina, 'Planta');
  const onde = await abrirMaisDoProjeto(pagina);
  estilos.cabecalho = await onde.evaluate((painel) => {
    const achar = (texto) => [...painel.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith(texto));
    const exportar = achar('Exportar');
    const renomear = achar('Renomear');
    if (!exportar || !renomear) return { faltou: true };
    const s = getComputedStyle(exportar);
    const v = getComputedStyle(renomear);
    return { borda: s.borderTopStyle, fonte: s.fontFamily, tamanho: s.fontSize, fonteVizinha: v.fontFamily, tamanhoVizinha: v.fontSize, vizinha: renomear.textContent.trim() };
  });
  await fecharMaisDoProjeto(pagina);
  for (const [nome, e, botao] of [['da barra do croqui', estilos.folha, 'Salvar'], ['do Mais da Planta', estilos.cabecalho, 'Exportar']]) {
    confere(!e.faltou, `(S5) o ${botao} ${nome} existe`);
    if (e.faltou) continue;
    const semBorda = nome.startsWith('da barra') ? e.borda === 'rgba(0, 0, 0, 0)' || e.borda === 'transparent' : e.borda === 'none';
    confere(semBorda, `(S5) o ${botao} ${nome} sem a borda do navegador (${e.borda})`);
    const tamanhoOk = nome.startsWith('da barra') ? e.tamanho === '16px' : e.tamanho === e.tamanhoVizinha;
    confere(e.fonte === e.fonteVizinha && tamanhoOk, `(S5) o ${botao} ${nome} com a fonte de "${e.vizinha}" (${JSON.stringify(e)})`);
  }
});

await bloco('C2 S7: a cota que a correção mudou fica destacada, sem círculo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Destaque');
  const L = [[0, 0], [4000, 0], [4000, 2000], [2000, 2000], [2000, 3000], [0, 3000], [0, 0]];
  await tracar(pagina, L);
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const topo = await cotaNoLado(pagina, 'cima');
  await tocarNaCota(pagina, topo);
  await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).check();
  await aplicarMedida(pagina);
  const esquerda = await cotaNoLado(pagina, 'esq');
  await tocarNaCota(pagina, esquerda);
  await digitarNoTeclado(pagina, String(Math.round(esquerda.v) + 300));
  await aplicarMedida(pagina);
  await pagina.waitForTimeout(200);
  const circulos = await pagina.locator('circle.destaque-ponto').count();
  confere(circulos === 0, `(S7) sem círculo de destaque (${circulos})`);
  const destacadas = await pagina.$$eval('g.cota.cota-destacada text.cota-valor', (els) => els.map((e) => getComputedStyle(e).fill));
  confere(destacadas.length >= 1, `(S7) a cota que a correção mudou fica destacada (${destacadas.length})`);
  confere(destacadas.every((cor) => cor === 'rgb(21, 67, 77)'), `(S7) o texto destacado sai em --azul (${JSON.stringify(destacadas)})`);
  await capturar(pagina, 'c2-s7-cota-destacada.png');
});

await bloco('C2 S4: a rolagem volta ao topo ao surgir erro e ao abrir painel', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Rolagem');
  await salaComDivisoria(pagina, { divisoria: false });
  const [alvo] = await valoresDasCotas(pagina);
  await abrirCota(pagina, alvo);
  await digitarNoTeclado(pagina, '3250');
  await aplicarMedida(pagina);
  // A cota corrigida fica travada; a oposta, corrigida para 2000, não fecha: o erro aparece no painel.
  const antes = await valoresDasCotas(pagina);
  const posicoes = antes.map((v, i) => (v === '3250' ? i : -1)).filter((i) => i >= 0);
  confere(posicoes.length === 2, `(S4) as duas horizontais leem 3250 (${JSON.stringify(antes)})`);
  const oposta = pagina.locator('g.cotas g.cota text.cota-valor').nth(posicoes[posicoes.length - 1]);
  const caixa = await oposta.boundingBox();
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await digitarNoTeclado(pagina, '2000');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"] [role=alert]', { timeout: 5_000 });
  const miolo = pagina.locator('section[aria-label="Corrigir medida"] .painel-miolo');
  confere(await miolo.evaluate((e) => e.scrollHeight > e.clientHeight), '(S4) o miolo do painel de erro tem o que rolar');
  await miolo.evaluate((e) => { e.scrollTop = 9999; });
  await pagina.waitForTimeout(100);
  confere((await miolo.evaluate((e) => e.scrollTop)) > 0, '(S4) o miolo rolou para baixo');
  // Outra tentativa com o mesmo valor que não fecha: o erro surge de novo e a rolagem volta ao topo.
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(200);
  confere((await miolo.evaluate((e) => e.scrollTop)) === 0, '(S4) ao surgir erro, a rolagem volta ao topo');
  await miolo.evaluate((e) => { e.scrollTop = 9999; });
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 });
  await tocarNaCota(pagina, await cotaNoLado(pagina, 'cima'));
  const novo = pagina.locator('section[aria-label="Corrigir medida"] .painel-miolo');
  confere((await novo.evaluate((e) => e.scrollTop)) === 0, '(S4) ao abrir um painel, a rolagem começa no topo');
});

await bloco('C2 S8: painel com erro de 4 linhas, deitado e em pé', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Quatro-linhas');
  await salaComDivisoria(pagina, { divisoria: false });
  const [alvo] = await valoresDasCotas(pagina);
  await abrirCota(pagina, alvo);
  await digitarNoTeclado(pagina, '3250');
  await aplicarMedida(pagina);
  const posicoes = (await valoresDasCotas(pagina)).map((v, i) => (v === '3250' ? i : -1)).filter((i) => i >= 0);
  const oposta = pagina.locator('g.cotas g.cota text.cota-valor').nth(posicoes[posicoes.length - 1]);
  const caixa = await oposta.boundingBox();
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  const corOposta = await pagina.$eval('g.cota-edicao text.cota-valor', (e) => getComputedStyle(e).fill);
  confere(corOposta === 'rgb(7, 122, 112)', `(S8) cota da oposta em edição sai em #077a70, sem o azul destacado (${corOposta})`);
  const bordaAplicar = await pagina.getByRole('button', { name: 'Aplicar', exact: true }).evaluate((e) => getComputedStyle(e).borderTopStyle);
  confere(bordaAplicar === 'none', `(S8) "Aplicar" sem borda do navegador (${bordaAplicar})`);
  await digitarNoTeclado(pagina, '2000');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"] [role=alert]', { timeout: 5_000 });
  const erro = pagina.locator('section[aria-label="Corrigir medida"] .painel-erro');
  const medido = await erro.evaluate((e) => {
    const cs = getComputedStyle(e);
    const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2;
    return { texto: e.textContent, linhas: Math.round(e.getBoundingClientRect().height / lh) };
  });
  console.log(`  (S8) erro no painel: ${medido.linhas} linhas (${JSON.stringify(medido.texto)})`);
  confere(medido.linhas >= 4, `(S8) o erro no painel ocupa ${medido.linhas} linhas (4 ou mais)`);
  await capturar(pagina, 'c2-s8-erro-deitado.png');
  await pagina.setViewportSize({ width: 820, height: 1180 });
  await pagina.waitForTimeout(400);
  await capturar(pagina, 'c2-s8-erro-em-pe.png');
});

// ---------------------------------------------------------------------------------------------------------
// PR 6b: gestos da caneta na ferramenta Parede. Arco na parede vira porta, retângulo na parede vira janela,
// rabisco apaga; "Era parede" desfaz a leitura errada com um toque; a dica e a ajuda "Como desenhar".
// Os traços são de caneta (`pen`), salvo o bloco do dedo. Os arcos e os rabiscos são gerados em mm.
// ---------------------------------------------------------------------------------------------------------

// Um arco de `a` a `b` (mm) que passa a `altura` da corda, do lado da normal positiva (`paraMais`) ou do outro.
// A mesma conta do arco do teste de `croqui::gestos`: as pontas são exatas e a amostra é a cada 10 graus.
function arcoEntre(a, b, altura, paraMais) {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const c = Math.hypot(dx, dy);
  const m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  let n = [-dy / c, dx / c];
  if ((n[1] < 0) === paraMais) n = [-n[0], -n[1]];
  const apice = [m[0] + n[0] * altura, m[1] + n[1] * altura];
  const r = (c * c / 4 + altura * altura) / (2 * altura);
  const centro = [apice[0] - n[0] * r, apice[1] - n[1] * r];
  const ang = (p) => Math.atan2(p[1] - centro[1], p[0] - centro[0]);
  const tau = 2 * Math.PI;
  const mod = (v) => ((v % tau) + tau) % tau;
  const [ta, tb, tm] = [ang(a), ang(b), ang(apice)];
  const ccw = mod(tb - ta);
  const varredura = mod(tm - ta) <= ccw ? ccw : ccw - tau;
  const passos = 2 * Math.max(1, Math.ceil((Math.abs(varredura) * 180) / Math.PI / 10));
  const saida = [];
  for (let i = 0; i <= passos; i++) {
    if (i === 0) saida.push(a);
    else if (i === passos) saida.push(b);
    else {
      const t = ta + (varredura * i) / passos;
      saida.push([centro[0] + r * Math.cos(t), centro[1] + r * Math.sin(t)]);
    }
  }
  return saida;
}

// Um rabisco de `passadas` trechos (7): os vértices vão de `inicio` a `fim` e alternam `amplitude` para um e
// para o outro lado do vetor `eixo`. Cada trecho cruza a parede que está no caminho.
function rabisco(inicio, fim, eixo, amplitude, passadas = 7) {
  const saida = [];
  for (let i = 0; i <= passadas; i++) {
    const t = i / passadas;
    const sinal = i % 2 === 0 ? 1 : -1;
    saida.push([
      inicio[0] + (fim[0] - inicio[0]) * t + eixo[0] * amplitude * sinal,
      inicio[1] + (fim[1] - inicio[1]) * t + eixo[1] * amplitude * sinal,
    ]);
  }
  return saida;
}

// Contagens do projeto exportado (o que um gesto muda: paredes e aberturas).
const contagemDoArquivo = (exportado) => ({
  paredes: Object.keys(exportado.paredes).length,
  aberturas: Object.keys(exportado.aberturas ?? {}).length,
});
const mesmaContagem = (a, b) => a.paredes === b.paredes && a.aberturas === b.aberturas;
const botaoEraParede = (pagina) => pagina.locator('.faixa-acao', { hasText: 'Era parede' });
const desfazer = (pagina) => pagina.getByRole('button', { name: /^Desfazer/ }).click();

// Espera o painel "Porta na parede" (ou janela) e fecha com "Fechar", para a folha ficar limpa.
async function fecharPainelDaAbertura(pagina) {
  await pagina.getByRole('button', { name: 'Fechar', exact: true }).click().catch(() => {});
  await pagina.waitForSelector('section[aria-label$="na parede"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
}

// Sala de 4 x 3 m: o arco de 900 mm na parede de baixo, para dentro da sala (y = -1500, x de -1100 a -200).
const ARCO_PORTA_DENTRO = () => arcoEntre([-1100, -1500], [-200, -1500], 270, true);
// O retângulo de uma janela sobre a parede `w` do arquivo: 1200 mm ao longo, centrado no corpo da parede (o
// corpo fica do lado que `lado_referencia` diz: "esquerdo" é à direita do sentido início -> fim), e `margem`
// mm além de cada face. Com o retângulo centrado no traço, o reconhecedor recusa (o centro sai do corpo).
function retanguloSobre(w, aoLongo = 1200, margem = 80) {
  const [dx, dy] = [w.fim.x - w.inicio.x, w.fim.y - w.inicio.y];
  const comp = Math.hypot(dx, dy);
  const u = [dx / comp, dy / comp];
  const direita = [dy / comp, -dx / comp];
  const sinal = w.lado_referencia === 'esquerdo' ? 1 : w.lado_referencia === 'direito' ? -1 : 0;
  const meio = [
    (w.inicio.x + w.fim.x) / 2 + direita[0] * sinal * (w.espessura / 2),
    (w.inicio.y + w.fim.y) / 2 + direita[1] * sinal * (w.espessura / 2),
  ];
  const ponto = (s, n) => [meio[0] + u[0] * s + direita[0] * n, meio[1] + u[1] * s + direita[1] * n];
  const [s, n] = [aoLongo / 2, w.espessura / 2 + margem];
  return [ponto(-s, -n), ponto(s, -n), ponto(s, n), ponto(-s, n), ponto(-s, -n)];
}
const RABISCO_NA_PORTA = () => rabisco([-1000, -1500], [-300, -1500], [0, 1], 300);
const RABISCO_NA_PAREDE_SEM_PORTA = () => rabisco([300, -1500], [1000, -1500], [0, 1], 300);

await bloco('PR6b arco vira porta: faixa, painel, lado e dobradiça no arquivo, e um Desfazer', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Gesto-porta');
  await salaComDivisoria(pagina, { divisoria: false });
  const antes = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, ARCO_PORTA_DENTRO());
  confere(await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.'), '(PR6b) o arco na parede vira porta, e a faixa diz "Porta de 900 mm."');
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(PR6b) a porta abre o painel dela, selecionada');
  confere(await botaoEraParede(pagina).isVisible(), '(PR6b) a faixa oferece "Era parede" ao lado da frase');
  const botaoFaixa = await botaoEraParede(pagina).evaluate((e) => ({ alvo: e.getBoundingClientRect().height, toque: getComputedStyle(e).pointerEvents, faixa: getComputedStyle(e.closest('.faixa-folha')).pointerEvents }));
  confere(botaoFaixa.alvo >= 44 && botaoFaixa.toque === 'auto' && botaoFaixa.faixa === 'none', `(PR6b) "Era parede" tem 44 px e só ele recebe toque (${JSON.stringify(botaoFaixa)})`);
  await capturar(pagina, 'pr6b-porta-por-arco.png');
  const com = await exportarProjeto(pagina);
  const portas = Object.values(com.aberturas);
  confere(portas.length === 1 && portas[0].tipo === 'porta' && portas[0].largura === 900, `(PR6b) a porta entra no arquivo com 900 mm (${JSON.stringify(portas.map((a) => [a.tipo, a.largura]))})`);
  const sentidoA = portas[0].sentido;
  await fecharPainelDaAbertura(pagina);
  await desfazer(pagina);
  confere(mesmaContagem(contagemDoArquivo(await exportarProjeto(pagina)), antes), '(PR6b) um Desfazer tira a porta inteira e volta às paredes de antes');
  // Mesmo arco, traçado ao contrário: a dobradiça tem de trocar de ponta, e o lado em que a porta abre não.
  await tracar(pagina, arcoEntre([-200, -1500], [-1100, -1500], 270, true), { id: 2 });
  confere(await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.'), '(PR6b) o mesmo arco ao contrário também vira porta');
  const ao_contrario = Object.values((await exportarProjeto(pagina)).aberturas)[0].sentido;
  confere(ao_contrario.dobradica !== sentidoA.dobradica && ao_contrario.abre_para_referencia === sentidoA.abre_para_referencia, `(PR6b) traçado ao contrário: a dobradiça troca de lado e o lado de abrir fica (${JSON.stringify(sentidoA)} -> ${JSON.stringify(ao_contrario)})`);
  await fecharPainelDaAbertura(pagina);
  await desfazer(pagina);
  // Arco do outro lado da parede (para fora da sala): o lado em que a porta abre tem de trocar.
  await tracar(pagina, arcoEntre([-1100, -1500], [-200, -1500], 270, false), { id: 3 });
  confere(await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.'), '(PR6b) o arco para fora da sala também vira porta');
  const para_fora = Object.values((await exportarProjeto(pagina)).aberturas)[0].sentido;
  confere(para_fora.abre_para_referencia !== sentidoA.abre_para_referencia && para_fora.dobradica === sentidoA.dobradica, `(PR6b) arco do outro lado: o lado de abrir troca e a dobradiça fica (${JSON.stringify(sentidoA)} -> ${JSON.stringify(para_fora)})`);
});

await bloco('PR6b Era parede da porta, da janela e do apagar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Era-parede');
  await salaComDivisoria(pagina, { divisoria: false });
  const antes = contagemDoArquivo(await exportarProjeto(pagina));
  // Porta lida por engano: "Era parede" tira a porta e cria as paredes com o mesmo traço.
  await tracar(pagina, ARCO_PORTA_DENTRO());
  await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.');
  await fecharPainelDaAbertura(pagina);
  await botaoEraParede(pagina).click();
  await pagina.waitForTimeout(300);
  const depoisPorta = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depoisPorta.aberturas === 0 && depoisPorta.paredes > antes.paredes, `(PR6b) Era parede da porta: sem porta e com paredes novas (${JSON.stringify(antes)} -> ${JSON.stringify(depoisPorta)})`);
  confere((await botaoEraParede(pagina).count()) === 0, '(PR6b) depois do Era parede o botão some');
  // Um Desfazer volta ao que era antes: o passo da porta saiu, e as paredes do Era parede são o passo seguinte.
  await desfazer(pagina);
  confere(mesmaContagem(contagemDoArquivo(await exportarProjeto(pagina)), antes), '(PR6b) um Desfazer depois do Era parede volta ao que era antes da porta');
  // Janela lida por engano: o mesmo.
  const sala_antes = await exportarProjeto(pagina);
  const parede_leste = Object.values(sala_antes.paredes).find((w) => Math.abs(w.fim.x - w.inicio.x) < 1 && Math.abs(w.fim.y - w.inicio.y) >= 3000);
  confere(Boolean(parede_leste), '(PR6b) a sala tem uma parede de 3 m ou mais, para a janela');
  await tracar(pagina, retanguloSobre(parede_leste), { id: 2 });
  confere(await esperarAvisoDaFolha(pagina, 'Janela de 1200 mm.'), '(PR6b) o retângulo na parede vira janela, e a faixa diz "Janela de 1200 mm."');
  await capturar(pagina, 'pr6b-janela-por-retangulo.png');
  const janela = Object.values((await exportarProjeto(pagina)).aberturas);
  confere(janela.length === 1 && janela[0].tipo === 'janela' && janela[0].largura === 1200, `(PR6b) a janela entra no arquivo com 1200 mm (${JSON.stringify(janela.map((a) => [a.tipo, a.largura]))})`);
  await botaoEraParede(pagina).click();
  await pagina.waitForTimeout(300);
  // O Era parede desfaz a janela (sem passo novo para trás). O retângulo sobre a parede que já existe não cria
  // parede: a faixa diz o motivo do croqui, e a sala fica como antes da janela (a janela não volta por desfazer).
  confere(Object.keys((await exportarProjeto(pagina)).aberturas).length === 0, '(PR6b) Era parede da janela tira a janela');
  confere(await esperarAvisoDaFolha(pagina, 'Era parede: a abertura saiu. Traço curto demais: a parede precisa ter pelo menos 100 mm.'), '(PR6b) o Era parede da janela diz que a abertura saiu e o motivo do croqui (o retângulo fino não vira parede)');
  confere(mesmaContagem(contagemDoArquivo(await exportarProjeto(pagina)), antes), '(PR6b) o Era parede da janela volta à sala: sem janela e sem parede nova');
  // Apagar lido por engano: um traço solto, apagado pelo rabisco, volta com "Era parede".
  await tracar(pagina, [[-1000, -1000], [-1000, -200]], { id: 3 });
  const com_parede_solta = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, rabisco([-1000, -950], [-1000, -250], [1, 0], 300), { id: 4 });
  confere(await esperarAvisoDaFolha(pagina, 'Parede apagada.'), '(PR6b) o rabisco sobre a parede solta apaga e a faixa diz "Parede apagada."');
  const apagada = contagemDoArquivo(await exportarProjeto(pagina));
  confere(apagada.paredes === com_parede_solta.paredes - 1, `(PR6b) a parede solta sai (${com_parede_solta.paredes} -> ${apagada.paredes})`);
  await botaoEraParede(pagina).click();
  await pagina.waitForTimeout(300);
  const volta = contagemDoArquivo(await exportarProjeto(pagina));
  confere(volta.paredes > apagada.paredes, `(PR6b) Era parede do apagar: a parede volta e o traço vira paredes (${apagada.paredes} -> ${volta.paredes})`);
  confere((await botaoEraParede(pagina).count()) === 0, '(PR6b) depois do Era parede do apagar o botão some');
  // Um Desfazer depois do Era parede tira só as paredes novas: a contagem volta à de com a parede solta.
  await desfazer(pagina);
  await pagina.waitForTimeout(300);
  const desfeito = contagemDoArquivo(await exportarProjeto(pagina));
  confere(mesmaContagem(desfeito, com_parede_solta), `(PR6b) um Desfazer depois do Era parede do apagar volta à contagem de com a parede solta (${JSON.stringify(com_parede_solta)} -> ${JSON.stringify(desfeito)})`);
});

await bloco('PR6b rabisco em parede com porta: pergunta, Cancelar não muda, Era parede no painel', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Rabisco-pergunta');
  await salaComDivisoria(pagina, { divisoria: true });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 0);
  await fecharPainelDaAbertura(pagina);
  await ferramenta(pagina, 'Parede').click();
  const antes = contagemDoArquivo(await exportarProjeto(pagina));
  confere(antes.aberturas === 1, `(PR6b) a porta na divisória está lá (${antes.aberturas})`);
  // Rabisco na divisória, fora do vão da porta (y de -1000 a -600): a parede é o alvo, e ela tem uma porta.
  await tracar(pagina, rabisco([0, -1000], [0, -600], [1, 0], 300), { id: 5 });
  confere(await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 }).then(() => true, () => false), '(PR6b) rabisco em parede com porta pergunta antes de apagar');
  const frases = await pagina.$$eval('section[aria-label="Confirmar apagar"] .painel-frase', (els) => els.map((e) => e.textContent));
  confere(frases.includes('1 abertura sai junto.'), `(PR6b) a pergunta diz que a porta sai junto (${JSON.stringify(frases)})`);
  await capturar(pagina, 'pr6b-rabisco-perguntando.png');
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  confere(mesmaContagem(contagemDoArquivo(await exportarProjeto(pagina)), antes), '(PR6b) Cancelar não muda nada');
  await tracar(pagina, rabisco([0, -1000], [0, -600], [1, 0], 300), { id: 6 });
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 });
  await pagina.locator('section[aria-label="Confirmar apagar"]').getByRole('button', { name: 'Era parede', exact: true }).click();
  await pagina.waitForTimeout(300);
  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depois.aberturas === 1 && depois.paredes > antes.paredes, `(PR6b) "Era parede" no painel não apaga nada e cria as paredes do traço (${JSON.stringify(antes)} -> ${JSON.stringify(depois)})`);
});

await bloco('PR6b Apagar do painel leva a porta, e um Desfazer volta tudo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar-porta');
  await salaComDivisoria(pagina, { divisoria: true });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 0);
  await fecharPainelDaAbertura(pagina);
  await ferramenta(pagina, 'Parede').click();
  const antes = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, rabisco([0, -1000], [0, -600], [1, 0], 300), { id: 7 });
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 });
  await pagina.locator('section[aria-label="Confirmar apagar"]').getByRole('button', { name: 'Apagar', exact: true }).click();
  await pagina.waitForTimeout(300);
  confere(await esperarAvisoDaFolha(pagina, 'Parede apagada.'), '(PR6b) Apagar da pergunta: a faixa diz "Parede apagada."');
  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depois.paredes === antes.paredes - 1 && depois.aberturas === 0, `(PR6b) a parede e a porta que saía junto somem (${JSON.stringify(antes)} -> ${JSON.stringify(depois)})`);
  await desfazer(pagina);
  confere(mesmaContagem(contagemDoArquivo(await exportarProjeto(pagina)), antes), '(PR6b) um Desfazer volta a parede e a porta');
});

await bloco('PR6b rabisco sobre a porta apaga a porta, e Era parede a devolve', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar-so-a-porta');
  await salaComDivisoria(pagina, { divisoria: false });
  await tracar(pagina, ARCO_PORTA_DENTRO());
  await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.');
  await fecharPainelDaAbertura(pagina);
  const com = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, RABISCO_NA_PORTA(), { id: 8 });
  confere(await esperarAvisoDaFolha(pagina, 'Porta apagada.'), '(PR6b) rabisco sobre a porta apaga a porta: "Porta apagada."');
  const sem = contagemDoArquivo(await exportarProjeto(pagina));
  confere(sem.aberturas === 0 && sem.paredes === com.paredes, `(PR6b) só a porta sai, as paredes ficam (${JSON.stringify(com)} -> ${JSON.stringify(sem)})`);
  await botaoEraParede(pagina).click();
  await pagina.waitForTimeout(300);
  const de_volta = contagemDoArquivo(await exportarProjeto(pagina));
  confere(de_volta.aberturas === 1, `(PR6b) Era parede devolve a porta com o desfazer do apagar (${JSON.stringify(de_volta)})`);
});

await bloco('PR6b recusa: gesto que não cabe não muda nada e não cria parede', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa-gesto');
  await salaComDivisoria(pagina, { divisoria: false });
  // Um traço solto de 800 mm (parede) e um arco de 900 mm de corda sobre ele: a porta não cabe no trecho.
  await tracar(pagina, [[-1000, -1000], [-1000, -200]]);
  const com = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, arcoEntre([-1000, -1050], [-1000, -150], 270, false), { id: 2 });
  await pagina.waitForTimeout(400);
  const aviso = await avisoDaFolha(pagina);
  confere(aviso !== null && aviso.includes('não cabe nesse trecho'), `(PR6b) o gesto que não cabe mostra a frase da recusa (${JSON.stringify(aviso)})`);
  confere((await botaoEraParede(pagina).count()) === 1, '(S1) a recusa também oferece "Era parede"');
  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(mesmaContagem(depois, com), `(PR6b) a recusa não muda nada (${JSON.stringify(com)} -> ${JSON.stringify(depois)})`);
});

await bloco('PR6b sala desenhada continua sala; com a ferramenta Porta, o arco vira porta (C3)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Sala-continua');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const sala = await contagem(pagina);
  confere(sala.paredes === 4 && sala.comodos === 1, `(PR6b) um retângulo desenhado continua sala: 4 paredes e 1 cômodo (${sala.paredes} e ${sala.comodos})`);
  await tracar(pagina, DIVISORIA, { id: 2 });
  const dividida = await contagem(pagina);
  confere(dividida.paredes === 5 && dividida.comodos === 2, `(PR6b) a divisória continua parede: 5 paredes e 2 cômodos (${dividida.paredes} e ${dividida.comodos})`);
  // Exportar vai à Planta e volta zerando a ferramenta (ver o README): a ferramenta Porta é escolhida depois.
  const antes = contagemDoArquivo(await exportarProjeto(pagina));
  await ferramenta(pagina, 'Porta').click();
  await tracar(pagina, ARCO_PORTA_DENTRO(), { id: 3 });
  // C3 (decisão do Felipe, 29/12/2026): com a Porta ligada, o arco junto da parede cria a porta, abre o painel
  // dela e a ferramenta volta a Parede.
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(C3) com a ferramenta Porta ligada, o arco cria a porta e abre o painel dela');
  confere((await ferramenta(pagina, 'Parede').getAttribute('aria-checked')) === 'true', '(C3) depois da porta pelo arco, a ferramenta volta a Parede');
  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depois.aberturas === antes.aberturas + 1 && depois.paredes === antes.paredes, `(C3) com a ferramenta Porta, o arco cria só a porta (${JSON.stringify(antes)} -> ${JSON.stringify(depois)})`);
});

// C3 (decisão do Felipe, 29/12/2026): com Porta, Janela ou Vão ligada, arrastar o dedo sobre a parede cria a
// abertura naquela largura. Celular em pé (402 x 874), com "Desenhar com o dedo" ligado.
await bloco('C3 porta e janela com o dedo no iPhone', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dedo-iphone');
  // Desde a etapa 2c, "Desenhar com o dedo" está no "Mais" do celular: liga por lá (sem desligar se já está ligado).
  confere(await ligarDedoPeloMais(pagina), '(C3) no celular, "Desenhar com o dedo" (no Mais) fica ligado');

  // Sala de 4 x 3 m desenhada com o dedo.
  await tracar(pagina, RETANGULO, { tipo: 'touch' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const sala = contagemDoArquivo(await exportarProjeto(pagina));
  confere(sala.paredes === 4, `(C3) a sala desenhada com o dedo tem 4 paredes (${sala.paredes})`);

  // Janela: 1200 mm do dedo sobre a parede de baixo (y = -1500) cria a janela de 1200 (tolerância de 50).
  await ferramenta(pagina, 'Janela').click();
  await tracar(pagina, [[-600, -1500], [600, -1500]], { tipo: 'touch', id: 2 });
  await pagina.waitForSelector('section[aria-label="Janela na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Janela na parede"]').count()) === 1, '(C3) o arraste com Janela abre o painel da janela');
  let projeto = await exportarProjeto(pagina);
  let janelas = Object.values(projeto.aberturas).filter((a) => a.tipo === 'janela');
  confere(janelas.length === 1 && Math.abs(janelas[0].largura - 1200) <= 50, `(C3) o arraste de 1200 mm cria janela de 1200 (${JSON.stringify(janelas.map((a) => a.largura))})`);
  await capturar(pagina, 'c3-iphone-janela.png');
  await fecharPainelDaAbertura(pagina);

  // Porta: 900 mm do dedo sobre a parede de cima (y = 1500) cria a porta de 900.
  await ferramenta(pagina, 'Porta').click();
  await tracar(pagina, [[-1700, 1500], [-800, 1500]], { tipo: 'touch', id: 3 });
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(C3) o arraste com Porta abre o painel da porta');
  confere((await ferramenta(pagina, 'Parede').getAttribute('aria-checked')) === 'true', '(C3) depois da porta pelo arraste, a ferramenta volta a Parede');
  await capturar(pagina, 'c3-iphone-porta.png');
  projeto = await exportarProjeto(pagina);
  let portas = Object.values(projeto.aberturas).filter((a) => a.tipo === 'porta');
  confere(portas.length === 1 && Math.abs(portas[0].largura - 900) <= 50, `(C3) o arraste de 900 mm cria porta de 900 (${JSON.stringify(portas.map((a) => a.largura))})`);
  await fecharPainelDaAbertura(pagina);

  // Retângulo de 1374 x 980 mm centrado na parede da direita (x = 2000), com Parede ligada: vira janela.
  // O traço do dedo tem tremor (até 15 mm no zoom do celular): a parede da direita fica perto de x = 2000.
  const parede_direita = Object.values(projeto.paredes).find((w) => Math.abs(w.inicio.x - 2000) < 50 && Math.abs(w.fim.x - 2000) < 50);
  confere(Boolean(parede_direita), '(C3) a sala tem a parede da direita (x = 2000)');
  await ferramenta(pagina, 'Parede').click();
  await tracar(pagina, retanguloSobre(parede_direita, 1374, 415), { tipo: 'touch', id: 4 });
  confere(await botaoEraParede(pagina).isVisible(), '(C3) o retângulo de 1374 x 980 vira janela, e a faixa mostra "Era parede"');
  projeto = await exportarProjeto(pagina);
  janelas = Object.values(projeto.aberturas).filter((a) => a.tipo === 'janela');
  confere(janelas.length === 2 && janelas.some((a) => Math.abs(a.largura - 1374) <= 50), `(C3) o retângulo cria a segunda janela, de cerca de 1374 mm (${JSON.stringify(janelas.map((a) => a.largura))})`);
  await fecharPainelDaAbertura(pagina);

  // Arrastar longe da parede com Porta não cria nada: a frase nova aparece e a Porta continua ligada.
  // A contagem vem antes de escolher a Porta: exportar vai à Planta e volta zerando a ferramenta.
  const antesDoLonge = contagemDoArquivo(await exportarProjeto(pagina));
  await ferramenta(pagina, 'Porta').click();
  await tracar(pagina, [[0, 0], [900, 0]], { tipo: 'touch', id: 5 });
  confere(await esperarAvisoDaFolha(pagina, 'Toque ou arraste na parede em que a porta fica.'), '(C3) arrastar longe da parede com Porta mostra a frase nova');
  confere((await ferramenta(pagina, 'Porta').getAttribute('aria-checked')) === 'true', '(C3) depois da recusa, a Porta continua ligada');
  const depoisDoLonge = contagemDoArquivo(await exportarProjeto(pagina));
  confere(mesmaContagem(depoisDoLonge, antesDoLonge), `(C3) a recusa longe da parede não cria nada (${JSON.stringify(antesDoLonge)} -> ${JSON.stringify(depoisDoLonge)})`);

  // Desfazer tira cada abertura num passo: a janela do retângulo, depois a porta, depois a janela do arraste.
  const quantas = async () => Object.keys((await exportarProjeto(pagina)).aberturas).length;
  await desfazer(pagina);
  confere((await quantas()) === 2, `(C3) Desfazer tira só a janela do retângulo (${await quantas()} aberturas restam)`);
  await desfazer(pagina);
  confere((await quantas()) === 1, `(C3) Desfazer tira só a porta (${await quantas()} aberturas restam)`);
  await desfazer(pagina);
  confere((await quantas()) === 0, `(C3) Desfazer tira a última janela (${await quantas()} aberturas restam)`);

  // Segurar o dedo 500 ms parado sobre a parede (y = 1500) é toque: com a Porta ligada, a porta de largura padrão
  // (800) e a ferramenta volta a Parede. A contagem já zerou a ferramenta, então ela é escolhida de novo.
  await ferramenta(pagina, 'Porta').click();
  const camaraDoToque = await camera(pagina);
  const [xToque, yToque] = naTela(camaraDoToque, -1000, 1500);
  await enviar(pagina, [{ t: 'pointerdown', id: 6, tipo: 'touch', x: xToque, y: yToque }]);
  await pagina.waitForTimeout(500);
  await enviar(pagina, [{ t: 'pointerup', id: 6, tipo: 'touch', x: xToque, y: yToque }]);
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1, '(C3) segurar o dedo parado sobre a parede abre o painel da porta');
  confere((await ferramenta(pagina, 'Parede').getAttribute('aria-checked')) === 'true', '(C3) o toque demorado devolve a ferramenta a Parede');
  let demorado = Object.values((await exportarProjeto(pagina)).aberturas);
  confere(demorado.length === 1 && demorado[0].tipo === 'porta' && demorado[0].largura === 800, `(C3) o toque demorado cria a porta de largura padrão 800 (${JSON.stringify(demorado.map((a) => [a.tipo, a.largura]))})`);
  await fecharPainelDaAbertura(pagina);
  await desfazer(pagina);
  confere((await quantas()) === 0, '(C3) Desfazer tira a porta do toque demorado');

  // Arco junto do canto: 800 mm ao longo da parede da direita (x = 2000, de y -1300 a -500, a 125 mm da parede de
  // baixo) e 1080 mm de altura para dentro da sala (o vértice do arco fica em x = 920). A porta nasce na parede
  // que foi desenhada, a da direita, e não na de baixo.
  await ferramenta(pagina, 'Porta').click();
  // Meia elipse montada aqui: 24 segmentos, semieixo 400 ao longo da parede (de y -1300 a -500) e 1080 para dentro.
  const meiaElipse = Array.from({ length: 25 }, (_, i) => {
    const f = (Math.PI * i) / 24;
    return [2000 - 1080 * Math.sin(f), -900 - 400 * Math.cos(f)];
  });
  await tracar(pagina, meiaElipse, { tipo: 'touch', id: 7 });
  await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 }).catch(() => {});
  await fecharPainelDaAbertura(pagina);
  const noCanto = await exportarProjeto(pagina);
  const portaDoCanto = Object.values(noCanto.aberturas).find((a) => a.tipo === 'porta');
  confere(Boolean(portaDoCanto), '(C3) o arco junto do canto cria uma porta');
  const paredeDaPorta = portaDoCanto ? noCanto.paredes[portaDoCanto.parede] : null;
  confere(Boolean(paredeDaPorta) && Math.abs(paredeDaPorta.inicio.x - 2000) < 50 && Math.abs(paredeDaPorta.fim.x - 2000) < 50, `(C3) a porta do canto nasce na parede da direita, não na de baixo (${JSON.stringify(paredeDaPorta && [paredeDaPorta.inicio, paredeDaPorta.fim])})`);
  confere(Boolean(portaDoCanto) && Math.abs(portaDoCanto.largura - 800) <= 50, `(C3) o arco de 800 por 1080 vira porta de 800 (${portaDoCanto && portaDoCanto.largura})`);
}, { width: 402, height: 874 });

// Etapa 2e (contrato etapa2e-croqui-mjs.md): a barra de baixo, o "Mais", girar e os dois níveis no celular.
// As ferramentas da barra de baixo; "Selecionar" (contrato 6a) é a primeira.
const FERRAMENTAS_DE_BAIXO = ['Selecionar', 'Parede', 'Porta', 'Janela', 'Vão', 'Apagar'];
const TAMANHOS_DO_CELULAR = [
  { largura: 402, altura: 874, desenhoMinimo: 550 },
  { largura: 402, altura: 714, desenhoMinimo: 390 },
  { largura: 375, altura: 667, desenhoMinimo: 340 },
  { largura: 320, altura: 568, desenhoMinimo: 230 },
  { largura: 360, altura: 740, desenhoMinimo: 390 },
  { largura: 390, altura: 760, desenhoMinimo: 390 },
];

// O estilo novo (30/12/2026): o que a cor e o lugar dizem no celular. As regras gerais de botão do celular são fortes e
// já apagaram estes sinais uma vez: ferramenta desligada, botão de perigo, "Desenhar com o dedo" ligado e os avisos.
for (const { largura, altura } of [{ largura: 402, altura: 874 }, { largura: 874, altura: 402 }]) {
  const rotulo = `(sinais ${largura} x ${altura})`;
  await bloco(`celular: sinais de cor e avisos ${largura} x ${altura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Sinais');
    const estilo = (localizador) =>
      localizador.evaluate((e) => {
        const c = getComputedStyle(e);
        return { fundo: c.backgroundColor, imagem: c.backgroundImage, texto: c.color, altura: e.getBoundingClientRect().height };
      });

    await abrirMais(pagina);
    const dedo = pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Desenhar com o dedo', exact: true });
    if ((await dedo.getAttribute('aria-pressed')) === 'true') await dedo.click();
    const desligado = await estilo(dedo);
    await dedo.click();
    const ligado = await estilo(dedo);
    confere(desligado.fundo === 'rgb(255, 255, 255)' && ligado.fundo === 'rgb(15, 90, 88)' && ligado.texto === 'rgb(255, 255, 255)', `${rotulo} "Desenhar com o dedo" é branco desligado e verde ligado (${JSON.stringify([desligado, ligado])})`);
    await dedo.click();
    await fecharMais(pagina);

    await ferramenta(pagina, 'Parede').click();
    const porta = await estilo(ferramenta(pagina, 'Porta'));
    confere(porta.fundo === 'rgba(0, 0, 0, 0)' && porta.imagem === 'none' && porta.texto === 'rgb(255, 255, 255)', `${rotulo} a ferramenta desligada não tem fundo e a letra é branca (${JSON.stringify(porta)})`);
    await pagina.locator('.botao-medida').first().click();
    const daEspessura = await pagina.locator('.painel-croqui .escolha').evaluateAll((els) => els.map((e) => [e.getAttribute('aria-pressed') === 'true', getComputedStyle(e).backgroundColor]));
    confere(daEspessura.filter(([ligada]) => ligada).length === 1 && daEspessura.every(([ligada, fundo]) => fundo === (ligada ? 'rgb(15, 90, 88)' : 'rgb(255, 255, 255)')), `${rotulo} só a espessura escolhida é verde (${JSON.stringify(daEspessura)})`);
    await capturar(pagina, `sinais-espessura-${largura}.png`);
    await pagina.locator('.painel-croqui').getByRole('button', { name: /^(Fechar|Cancelar)$/ }).first().click();
    const ligar = pagina.getByRole('button', { name: 'Ligar desenhar com o dedo', exact: true });
    const caixaDoLigar = await estilo(ligar);
    confere(caixaDoLigar.altura >= 44, `${rotulo} "Dedo desligado. Ligar" tem 44 px de toque (${caixaDoLigar.altura})`);
    await ligar.click();

    await tracar(pagina, RETANGULO, { tipo: 'touch' });
    await ajustar(pagina);
    await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
    await ferramenta(pagina, 'Porta').click();
    await tocarMm(pagina, -2000, 0);
    await pagina.waitForSelector('section[aria-label="Porta na parede"]', { timeout: 5_000 });
    await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
    await ferramenta(pagina, 'Janela').click();
    await tocarMm(pagina, 2000, 0);
    await pagina.waitForSelector('section[aria-label="Janela na parede"]', { timeout: 5_000 });
    const bordas = await pagina.$$eval('.painel-croqui .campo-medida', (els) => els.map((e) => [e.classList.contains('ativo'), getComputedStyle(e).borderTopColor]));
    confere(bordas.length > 1 && bordas.every(([ativo, cor]) => cor === (ativo ? 'rgb(10, 125, 117)' : 'rgb(205, 218, 219)')) && bordas.filter(([ativo]) => ativo).length === 1, `${rotulo} só o campo que o teclado mexe tem a borda verde (${JSON.stringify(bordas)})`);
    await capturar(pagina, `sinais-janela-${largura}.png`);
    await pagina.getByRole('button', { name: 'Fechar', exact: true }).click();
    await ferramenta(pagina, 'Apagar').click();
    await tocarMm(pagina, -2000, 1000);
    const perigo = pagina.locator('.painel-croqui .botao-perigo');
    await perigo.waitFor({ timeout: 5_000 });
    const corDoPerigo = await estilo(perigo);
    confere(corDoPerigo.fundo === 'rgb(155, 44, 44)' && corDoPerigo.imagem === 'none', `${rotulo} o botão que apaga a parede com porta é vermelho (${JSON.stringify(corDoPerigo)})`);
    await capturar(pagina, `sinais-perigo-${largura}.png`);
    await pagina.locator('.painel-croqui').getByRole('button', { name: 'Cancelar', exact: true }).click();

    // Parede de frente: o contador não cobre a miniatura.
    await ferramenta(pagina, 'Parede').click();
    await ajustar(pagina);
    await tocarMm(pagina, 1000, 1500);
    await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
    await pagina.waitForSelector('section.vista-parede .contador-medidas', { timeout: 5_000 });
    await pagina.waitForTimeout(800);
    const cobre = await pagina.evaluate(() => {
      const [a, b] = ['.contador-medidas', '.miniatura-da-parede'].map((q) => document.querySelector(`section.vista-parede ${q}`).getBoundingClientRect());
      return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    });
    confere(!cobre, `${rotulo} na parede de frente, o contador não cobre a miniatura`);
    await capturar(pagina, `sinais-parede-${largura}.png`);

    // As escolhas do ponto: brancas (nenhuma nasce escolhida).
    await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).click();
    await pagina.waitForSelector('.painel-croqui .escolha', { timeout: 5_000 });
    const escolhas = await pagina.$$eval('.painel-croqui .escolha', (els) => els.map((e) => [e.getAttribute('aria-pressed') === 'true', getComputedStyle(e).backgroundColor, Math.round(e.getBoundingClientRect().height)]));
    confere(escolhas.length > 5 && escolhas.every(([ligada, fundo, alto]) => !ligada && fundo === 'rgb(255, 255, 255)' && alto >= 44), `${rotulo} as escolhas do ponto são brancas, com 44 px ou mais (${JSON.stringify(escolhas.slice(0, 3))})`);
    await capturar(pagina, `sinais-ponto-${largura}.png`);
    await pagina.locator('.painel-croqui').getByRole('button', { name: 'Fechar', exact: true }).click();

    // Planta: a falha de salvar aparece sem rolar a página.
    await clicarAba(pagina, 'Planta');
    await testeDoWorker(pagina, { falharProxima: 1 });
    await pagina.getByRole('button', { name: /^Salvar/ }).first().click();
    await pagina.getByText('Não foi possível guardar').first().waitFor({ timeout: 10_000 });
    await pagina.getByRole('button', { name: /^Salvar/ }).first().click(); // com o aparelho parado, salvar recusa
    await pagina.locator('.corpo').getByText('Não foi possível salvar').first().waitFor({ timeout: 10_000 });
    await pagina.waitForTimeout(300);
    const avisos = await pagina.evaluate(() =>
      [...document.querySelectorAll('.corpo > .erro, .corpo > .aviso, .corpo > .avisos, .erro-forte')].map((e) => {
        const r = e.getBoundingClientRect();
        return { texto: e.textContent.slice(0, 60), topo: Math.round(r.top), base: Math.round(r.bottom), janela: window.innerHeight };
      }),
    );
    confere(avisos.length > 1 && avisos.every((a) => a.topo >= 0 && a.base <= a.janela), `${rotulo} na Planta, a falha de salvar aparece sem rolar (${JSON.stringify(avisos)})`);
    await capturar(pagina, `sinais-planta-${largura}.png`);
  }, { width: largura, height: altura });
}

// Celular: a barra de baixo e o desenho, com uma sala desenhada com o dedo (4 paredes no projeto exportado).
for (const { largura, altura, desenhoMinimo } of TAMANHOS_DO_CELULAR) {
  const rotulo = `(2e ${largura} x ${altura})`;
  await bloco(`celular: barra de baixo e desenho ${largura} x ${altura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Barra-de-baixo');
    confere(await ligarDedoPeloMais(pagina), `${rotulo} "Desenhar com o dedo" fica ligado pelo Mais`);
    await tracar(pagina, RETANGULO, { tipo: 'touch' });
    await ajustar(pagina);
    await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
    confere(contagemDoArquivo(await exportarProjeto(pagina)).paredes === 4, `${rotulo} a sala desenhada com o dedo tem 4 paredes`);

    // Com o painel fechado, a página não rola nem na vertical nem na lateral, e o desenho tem a altura mínima.
    const rolagem = await pagina.evaluate(() => ({
      vertical: document.documentElement.scrollHeight <= window.innerHeight,
      lateral: document.documentElement.scrollWidth <= window.innerWidth,
    }));
    confere(rolagem.vertical && rolagem.lateral, `${rotulo} com o painel fechado, a página não rola (${JSON.stringify(rolagem)})`);
    const alturaDaFolha = await pagina.evaluate(() => Math.round(document.querySelector('svg.folha').getBoundingClientRect().height));
    confere(alturaDaFolha > desenhoMinimo, `${rotulo} o desenho tem mais de ${desenhoMinimo} px de altura (${alturaDaFolha} px)`);
    await capturar(pagina, `2-celular-barra-${largura}x${altura}.png`);

    // Trocar pelas 6 ferramentas não muda a caixa da folha nem o transform da câmera.
    const caixaDaFolha = () =>
      pagina.evaluate(() => {
        const r = document.querySelector('svg.folha').getBoundingClientRect();
        return [r.left, r.top, r.width, r.height].map((v) => Math.round(v)).join(',');
      });
    const caixaAntes = await caixaDaFolha();
    const cameraAntes = await transformacaoDaCamera(pagina);
    const mudaram = [];
    for (const nome of FERRAMENTAS_DE_BAIXO) {
      await ferramenta(pagina, nome).click();
      if ((await caixaDaFolha()) !== caixaAntes || (await transformacaoDaCamera(pagina)) !== cameraAntes) mudaram.push(nome);
    }
    confere(mudaram.length === 0, `${rotulo} trocar pelas 6 ferramentas não muda a caixa da folha nem a câmera (mudaram: ${JSON.stringify(mudaram)})`);

    // As 7 colunas: 44 x 44 ou mais, sem uma cobrir a outra, e o texto de cada uma inteiro.
    const colunas = await pagina.$$eval('.ferramentas-de-baixo button', (els) =>
      els.map((e) => {
        const r = e.getBoundingClientRect();
        return { nome: e.getAttribute('aria-label') ?? e.textContent.trim(), x: r.left, y: r.top, w: r.width, h: r.height, cabe: e.scrollWidth <= e.clientWidth };
      }),
    );
    confere(colunas.length === 7, `${rotulo} a barra de baixo tem 7 colunas (${colunas.length})`);
    confere(colunas.every((c) => c.w >= 44 && c.h >= 44), `${rotulo} as colunas têm 44 x 44 ou mais (${JSON.stringify(colunas.map((c) => [c.nome, Math.round(c.w), Math.round(c.h)]))})`);
    const cobertas = [];
    colunas.forEach((a, i) =>
      colunas.slice(i + 1).forEach((b) => {
        const separados = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
        if (!separados) cobertas.push(`${a.nome}/${b.nome}`);
      }),
    );
    confere(cobertas.length === 0, `${rotulo} nenhum botão cobre o outro (${JSON.stringify(cobertas)})`);
    confere(colunas.every((c) => c.cabe), `${rotulo} o texto de cada coluna cabe (scrollWidth <= clientWidth) (não cabem: ${JSON.stringify(colunas.filter((c) => !c.cabe).map((c) => c.nome))})`);

    // Contraste de 4,5 ou mais no texto dos 7 botões: com cada ferramenta ligada, e com o "Mais" aberto.
    for (const nome of FERRAMENTAS_DE_BAIXO) {
      await ferramenta(pagina, nome).click();
      await conferirContrastes(pagina, `${rotulo} com ${nome} ligada`);
    }
    await abrirMais(pagina);
    await conferirContrastes(pagina, `${rotulo} com o Mais aberto`);
    await fecharMais(pagina);

    // A frase de cada ferramenta cabe inteira na faixa de 46 px.
    const faixas = {};
    for (const nome of FERRAMENTAS_DE_BAIXO) {
      await ferramenta(pagina, nome).click();
      faixas[nome] = await opcoesCabem(pagina);
    }
    confere(Object.values(faixas).every((f) => f && f.altura === 46 && f.dentro && !f.cortado && f.texto.length > 0), `${rotulo} a faixa de opções tem 46 px e a frase de cada ferramenta cabe inteira (${JSON.stringify(faixas)})`);
    confere(Boolean(faixas.Apagar?.texto.includes('Toque na parede ou na abertura que quer apagar.')), `${rotulo} a frase de Apagar é a de sempre`);

    // Com "Desenhar com o dedo" desligado, a faixa do Parede traz "Ligar" junto de Espessura e Altura, e cabe.
    await abrirMais(pagina);
    await pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Desenhar com o dedo', exact: true }).click();
    await fecharMais(pagina);
    await ferramenta(pagina, 'Parede').click();
    const ligar = pagina.getByRole('button', { name: 'Ligar desenhar com o dedo', exact: true });
    const textoDoLigar = await ligar.innerText().catch(() => '');
    const desligado = await opcoesCabem(pagina);
    confere(
      Boolean(desligado && desligado.altura === 46 && desligado.dentro && !desligado.cortado && /Espessura/.test(desligado.texto) && /Altura/.test(desligado.texto) && textoDoLigar.includes('Dedo desligado. Ligar')),
      `${rotulo} com o dedo desligado, "Ligar", Espessura e Altura cabem na faixa de 46 px (${JSON.stringify(desligado)})`,
    );
    await ligar.click();
    confere((await ligar.count()) === 0, `${rotulo} "Ligar" some quando o dedo volta a ligar`);
  }, { width: largura, height: altura });
}

// Celular em 402 x 874: cada item do "Mais" funciona.
await bloco('celular: o botão Mais', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Mais-celular');
  confere(await ligarDedoPeloMais(pagina), '(2e Mais) "Desenhar com o dedo" fica ligado pelo Mais');
  await tracar(pagina, RETANGULO, { tipo: 'touch' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const mais = pagina.locator('section[aria-label="Mais"]');
  const maisFechou = () => pagina.waitForSelector('section[aria-label="Mais"]', { state: 'detached', timeout: 5_000 }).then(() => true, () => false);

  // Ajustar: depois de uma pinça, o Ajustar do Mais devolve a câmera e fecha o painel.
  const cameraInicial = await camera(pagina);
  await pinçarParaFora(pagina);
  const aposPinca = await camera(pagina);
  confere(!mesmaCamera(cameraInicial, aposPinca), '(2e Mais) a pinça muda a câmera');
  await abrirMais(pagina);
  await capturar(pagina, '2-celular-mais-402x874.png');
  await mais.getByRole('button', { name: 'Ajustar', exact: true }).click();
  confere(await maisFechou(), '(2e Mais) Ajustar fecha o Mais');
  confere(!mesmaCamera(aposPinca, await camera(pagina)), '(2e Mais) Ajustar muda a câmera depois da pinça');

  // "Desenhar com o dedo" liga e desliga sem fechar o Mais; desligado, o traço do dedo não cria parede.
  await abrirMais(pagina);
  const itemDedo = mais.getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  await itemDedo.click();
  confere((await itemDedo.getAttribute('aria-pressed')) === 'false', '(2e Mais) "Desenhar com o dedo" desliga ao tocar');
  confere((await mais.count()) === 1, '(2e Mais) desligar o dedo não fecha o Mais');
  await fecharMais(pagina);
  const antesDesligado = contagemDoArquivo(await exportarProjeto(pagina));
  await ferramenta(pagina, 'Parede').click();
  await tracar(pagina, [[-1000, -1000], [-1000, -200]], { tipo: 'touch', id: 2 });
  await pagina.waitForTimeout(400);
  const depoisDesligado = contagemDoArquivo(await exportarProjeto(pagina));
  confere(mesmaContagem(antesDesligado, depoisDesligado), `(2e Mais) com o dedo desligado, o traço não cria parede (${JSON.stringify(antesDesligado)} -> ${JSON.stringify(depoisDesligado)})`);

  // "Ligar" (na faixa, com o dedo desligado) religa, e o traço volta a criar a parede.
  await ferramenta(pagina, 'Parede').click();
  await pagina.getByRole('button', { name: 'Ligar desenhar com o dedo', exact: true }).click();
  const antesLigado = contagemDoArquivo(await exportarProjeto(pagina));
  await ferramenta(pagina, 'Parede').click();
  await tracar(pagina, [[-1000, -1000], [-1000, -200]], { tipo: 'touch', id: 3 });
  await pagina.waitForTimeout(400);
  const depoisLigado = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depoisLigado.paredes === antesLigado.paredes + 1, `(2e Mais) com "Ligar", o traço do dedo cria a parede (${antesLigado.paredes} -> ${depoisLigado.paredes})`);

  // "Como desenhar" abre a ajuda no lugar do Mais; Esc fecha a ajuda.
  await abrirMais(pagina);
  await mais.getByRole('button', { name: 'Como desenhar', exact: true }).click();
  confere(await pagina.waitForSelector('section[aria-label="Como desenhar"]', { timeout: 5_000 }).then(() => true, () => false), '(2e Mais) "Como desenhar" abre a ajuda');
  await pagina.keyboard.press('Escape');
  confere(await pagina.waitForSelector('section[aria-label="Como desenhar"]', { state: 'detached', timeout: 5_000 }).then(() => true, () => false), '(2e Mais) Esc fecha a ajuda');

  // "Exportar" baixa o .axarq e fecha o Mais.
  await abrirMais(pagina);
  const [baixado] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    mais.getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  confere(baixado.suggestedFilename().endsWith('.axarq'), `(2e Mais) "Exportar" baixa o .axarq (${baixado.suggestedFilename()})`);
  confere(await maisFechou(), '(2e Mais) Exportar fecha o Mais');

  // "Renomear" com o teclado: "Casa 12" (com número) muda o nome no projeto exportado.
  await abrirMais(pagina);
  const campoNome = mais.getByLabel('Nome do projeto', { exact: true });
  await campoNome.click();
  await pagina.keyboard.press('Control+A');
  await pagina.keyboard.type('Casa 12');
  confere((await campoNome.inputValue()) === 'Casa 12', '(2e Mais) o nome digitado com o teclado fica no campo');
  await mais.getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.waitForTimeout(300);
  if ((await mais.count()) > 0) await fecharMais(pagina);
  const comNome = await exportarProjeto(pagina);
  confere(JSON.stringify(comNome).includes('"Casa 12"'), '(2e Mais) renomear para "Casa 12" muda o nome no projeto exportado');

  // Esc fecha o Mais.
  await abrirMais(pagina);
  await pagina.keyboard.press('Escape');
  confere(await maisFechou(), '(2e Mais) Esc fecha o Mais');
}, { width: 402, height: 874 });

// Celular deitado (874 x 402, etapa 2f): o painel da porta inteiro na janela, com 380 px ou mais; as fileiras 1 a 3
// do teclado inteiras dentro do miolo, sem rolar; "Apagar porta", "Fechar" e "Aplicar" inteiros na janela.
async function conferirPainelDeitadoDaPorta(pagina, painel) {
  const janela = await pagina.evaluate(() => ({ largura: window.innerWidth, altura: window.innerHeight }));
  const dentroDaJanela = (r) => Boolean(r) && r.x >= 0 && r.y >= 0 && r.x + r.width <= janela.largura && r.y + r.height <= janela.altura;
  const caixa = await painel.boundingBox();
  confere(
    Boolean(caixa) && caixa.height >= 380 && dentroDaJanela(caixa),
    `(2f girar 874 x 402) o painel da porta inteiro na janela, com 380 px ou mais (${JSON.stringify(caixa)})`,
  );
  const miolo = await painel.locator('.painel-miolo').boundingBox();
  const foraDoMiolo = [];
  for (const numero of ['1', '2', '3', '4', '5', '6', '7', '8', '9']) {
    const tecla = await painel.getByRole('button', { name: numero, exact: true }).boundingBox();
    const cabe = Boolean(tecla && miolo) && tecla.x >= miolo.x && tecla.y >= miolo.y && tecla.x + tecla.width <= miolo.x + miolo.width && tecla.y + tecla.height <= miolo.y + miolo.height && dentroDaJanela(tecla);
    if (!cabe) foraDoMiolo.push(numero);
  }
  confere(foraDoMiolo.length === 0, `(2f girar 874 x 402) as fileiras 1 a 3 do teclado cabem no miolo sem rolar (fora: ${JSON.stringify(foraDoMiolo)})`);
  for (const nome of ['Apagar porta', 'Fechar', 'Aplicar']) {
    const r = await painel.getByRole('button', { name: nome, exact: true }).boundingBox();
    confere(dentroDaJanela(r), `(2f girar 874 x 402) "${nome}" inteiro na janela (${JSON.stringify(r)})`);
  }
}

// Girar: 402 x 874 -> 874 x 402 -> 1180 x 820 -> 402 x 874, com o painel de uma porta aberto e um número digitado.
await bloco('celular: girar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Girar-celular');
  await ligarDedoPeloMais(pagina);
  await tracar(pagina, RETANGULO, { tipo: 'touch' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Porta').click();
  await tracar(pagina, [[-1700, 1500], [-800, 1500]], { tipo: 'touch', id: 3 });
  const painelPorta = pagina.locator('section[aria-label="Porta na parede"]');
  await painelPorta.waitFor({ timeout: 5_000 }).catch(() => {});
  confere((await painelPorta.count()) === 1, '(2e girar) o arraste com Porta abre o painel da porta');
  await digitarNoTeclado(pagina, '850');
  confere((await painelPorta.innerText()).includes('850'), '(2e girar) o número digitado aparece no painel da porta');
  for (const [largura, altura] of [[874, 402], [1180, 820], [402, 874]]) {
    const errosAntes = erros.length;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    confere((await painelPorta.count()) === 1 && (await painelPorta.innerText()).includes('850'), `(2e girar) em ${largura} x ${altura} o painel da porta segue com o 850`);
    confere((await abaEscolhida(pagina)).includes('Croqui') && (await pagina.innerText('body')).includes('Girar-celular'), `(2e girar) em ${largura} x ${altura} o projeto e a aba Croqui continuam`);
    confere(erros.length === errosAntes, `(2e girar) sem erro no console em ${largura} x ${altura} (${erros.slice(errosAntes).join(' | ')})`);
    if (largura === 874 && altura === 402) await conferirPainelDeitadoDaPorta(pagina, painelPorta);
    await capturar(pagina, `2-celular-girar-${largura}x${altura}.png`);
  }
  // Celular deitado (874 x 402): "Fechar" do painel da porta fecha o painel. Antes do arquivo, que troca de aba e fecha o painel.
  await pagina.setViewportSize({ width: 874, height: 402 });
  await pagina.waitForTimeout(400);
  await painelPorta.getByRole('button', { name: 'Fechar', exact: true }).click();
  await painelPorta.waitFor({ state: 'detached', timeout: 5_000 }).catch(() => {});
  confere((await painelPorta.count()) === 0, '(2f girar 874 x 402) tocar em "Fechar" fecha o painel da porta');

  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depois.paredes === 4, `(2e girar) o projeto continua com 4 paredes (${depois.paredes})`);
}, { width: 402, height: 874 });

// Girar com dois níveis: o nível escolhido continua em cada tamanho.
await bloco('celular: girar com dois níveis', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await abrirDoisNiveis(pagina);
  const seletor = pagina.locator('label.rotulo-campo select.campo');
  await seletor.selectOption({ label: 'Superior' });
  for (const [largura, altura] of [[874, 402], [1180, 820], [402, 874]]) {
    const errosAntes = erros.length;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    confere((await seletor.locator('option:checked').textContent())?.trim() === 'Superior', `(2e girar, dois níveis) em ${largura} x ${altura} o nível continua Superior`);
    confere(erros.length === errosAntes, `(2e girar, dois níveis) sem erro no console em ${largura} x ${altura} (${erros.slice(errosAntes).join(' | ')})`);
  }
}, { width: 402, height: 874 });

// Dois níveis em 375 x 667: o seletor sobre o desenho, sem cobrir "Faltam N medidas", e a troca de nível.
await bloco('celular: dois níveis', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await abrirDoisNiveis(pagina);
  const seletor = pagina.locator('label.rotulo-campo select.campo');
  const caixaSeletor = await seletor.boundingBox();
  const caixaFolha = await pagina.locator('svg.folha').boundingBox();
  const contador = await pagina.locator('button.contador-medidas').boundingBox().catch(() => null);
  confere(
    Boolean(caixaSeletor && caixaFolha && caixaSeletor.x >= caixaFolha.x && caixaSeletor.y >= caixaFolha.y && caixaSeletor.x + caixaSeletor.width <= caixaFolha.x + caixaFolha.width && caixaSeletor.y + caixaSeletor.height <= caixaFolha.y + caixaFolha.height),
    '(2e dois níveis, 375 x 667) o seletor de nível fica sobre o desenho',
  );
  confere(!contador || !caixasSeCruzam(caixaSeletor, contador), `(2e dois níveis, 375 x 667) o seletor não cobre "Faltam N medidas" (o contador ${contador ? 'existe' : 'não existe'} neste projeto)`);
  await capturar(pagina, '2-celular-dois-niveis-terreo-375x667.png');
  await seletor.selectOption({ label: 'Superior' });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  const valores = await valoresDasCotas(pagina);
  confere(valores.length >= 2 && !valores.some((v) => v.startsWith('4')), `(2e dois níveis) trocar para o Superior mostra só as cotas dele (${JSON.stringify(valores)})`);
  await capturar(pagina, '2-celular-dois-niveis-superior-375x667.png');
}, { width: 375, height: 667 });

await bloco('PR6b obra do desktop sem nível: arco vira porta sem criar nível', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', OBRA_BYTES)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const antes = await exportarProjeto(pagina);
  confere(semNivel(antes), '(PR6b) a obra do desktop começa sem nível');
  // Uma parede com pelo menos 1,5 m: o arco de 900 mm vai no meio dela, para o lado da normal positiva.
  const parede = Object.values(antes.paredes).find((w) => Math.hypot(w.fim.x - w.inicio.x, w.fim.y - w.inicio.y) >= 1500);
  confere(Boolean(parede), '(PR6b) a obra tem uma parede de 1,5 m ou mais para o arco');
  const tamanho = Math.hypot(parede.fim.x - parede.inicio.x, parede.fim.y - parede.inicio.y);
  const u = [(parede.fim.x - parede.inicio.x) / tamanho, (parede.fim.y - parede.inicio.y) / tamanho];
  const meio = [parede.inicio.x + (u[0] * tamanho) / 2, parede.inicio.y + (u[1] * tamanho) / 2];
  const p1 = [meio[0] - (u[0] * 450), meio[1] - (u[1] * 450)];
  const p2 = [meio[0] + (u[0] * 450), meio[1] + (u[1] * 450)];
  await tracar(pagina, arcoEntre(p1, p2, 270, true));
  confere(await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.'), '(PR6b) na obra sem nível, o arco vira porta');
  const depois = await exportarProjeto(pagina);
  confere(semNivel(depois), '(PR6b) o gesto não cria nível (a obra continua sem nível)');
  const [c_antes, c_depois] = [contagemDoArquivo(antes), contagemDoArquivo(depois)];
  confere(c_depois.aberturas === c_antes.aberturas + 1 && c_depois.paredes === c_antes.paredes, `(PR6b) a obra ganha só a porta (${JSON.stringify(c_antes)} -> ${JSON.stringify(c_depois)})`);
});

await bloco('PR6b dica, ajuda "Como desenhar" e a barra numa linha', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Ajuda');
  await pagina.waitForSelector('p.dica-folha', { timeout: 20_000 });
  await capturar(pagina, 'pr6b-folha-vazia.png');
  const dica = (await pagina.innerText('p.dica-folha')).trim();
  confere(dica.split('\n').length === 2 && dica.endsWith('Arco na parede vira porta, retângulo vira janela, rabisco apaga.'), `(PR6b) a folha vazia tem a segunda linha dos gestos (${JSON.stringify(dica)})`);
  await abrirMais(pagina);
  const botao = pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Como desenhar', exact: true });
  const caixa = await botao.boundingBox();
  confere(caixa && Math.round(caixa.width) >= 44 && Math.round(caixa.height) >= 44, `(PR6b) o "?" tem 44 px ou mais (${JSON.stringify(caixa)})`);
  await botao.click();
  await pagina.waitForSelector('section[aria-label="Como desenhar"]', { timeout: 5_000 });
  const linhas = await pagina.$$eval('section[aria-label="Como desenhar"] .ajuda-linha', (els) =>
    els.map((el) => ({
      texto: el.querySelector('p')?.textContent ?? '',
      svg: [el.querySelector('svg.ajuda-desenho')?.getAttribute('viewBox'), el.querySelector('svg.ajuda-desenho')?.getBoundingClientRect().width, el.querySelector('svg.ajuda-desenho')?.getBoundingClientRect().height],
    })),
  );
  confere(linhas.length === 4, `(PR6b) a ajuda tem quatro linhas (${linhas.length})`);
  confere(linhas.every((l) => l.svg[0] === '0 0 64 40' && l.svg[1] === 64 && l.svg[2] === 40), `(PR6b) cada desenho é de 64 x 40 px (${JSON.stringify(linhas.map((l) => l.svg))})`);
  confere(linhas.map((l) => l.texto).join('|').includes('Traço') && linhas.map((l) => l.texto).join('|').includes('Arco na parede') && linhas.map((l) => l.texto).join('|').includes('Retângulo na parede') && linhas.map((l) => l.texto).join('|').includes('Rabisco'), `(PR6b) a ajuda diz traço, arco, retângulo e rabisco (${JSON.stringify(linhas.map((l) => l.texto))})`);
  await capturar(pagina, 'pr6b-ajuda.png');
  await pagina.locator('section[aria-label="Como desenhar"]').getByRole('button', { name: 'Fechar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Como desenhar"]', { state: 'detached', timeout: 5_000 });
  // Um projeto de um nível, deitado: a barra continua em uma linha, com a frase "Salvar alterações" depois de um traço.
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const altura = await pagina.evaluate(() => Math.round(document.querySelector('.barra-do-pe').getBoundingClientRect().height));
  confere(altura <= 50, `(PR6b) deitado, com um nível e alteração pendente, a barra segue em uma linha (${altura} px)`);
  await pagina.setViewportSize({ width: 820, height: 1180 });
  await pagina.waitForTimeout(400);
  await capturar(pagina, 'pr6b-em-pe.png');
});

await bloco('PR6b dedo com "Desenhar com o dedo" ligado também faz gesto', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dedo-gesto');
  await salaComDivisoria(pagina, { divisoria: false });
  await pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true }).click();
  confere((await pagina.getByRole('button', { name: 'Desenhar com o dedo', exact: true }).getAttribute('aria-pressed')) === 'true', '(PR6b) "Desenhar com o dedo" ligado');
  await tracar(pagina, ARCO_PORTA_DENTRO(), { tipo: 'touch', id: 3 });
  confere(await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.'), '(PR6b) o arco feito com o dedo (com "Dedo" ligado) vira porta');
  const portas = Object.values((await exportarProjeto(pagina)).aberturas);
  confere(portas.length === 1 && portas[0].tipo === 'porta', `(PR6b) a porta do dedo entra no arquivo (${JSON.stringify(portas.map((a) => a.tipo))})`);
});

// ---------------------------------------------------------------------------------------------------------
// Correções dos gestos (correcoes-gestos.md): S1 recusa com "Era parede"; S7 dois toques e só leitura; S3, S5 e S6
// (ajuda, Esc e dica); C3 zoom e nível; C4 parede direita; C1 reforço da divisória.
// ---------------------------------------------------------------------------------------------------------

// Os paredes do arquivo exportado, em uma linha por parede (mm arredondados), em ordem: para comparar duas salas.
async function paredesDoArquivo(pagina) {
  const exportado = await exportarProjeto(pagina);
  return Object.values(exportado.paredes)
    .map((w) => [w.inicio.x, w.inicio.y, w.fim.x, w.fim.y].map((v) => Math.round(v)).join(','))
    .sort();
}

// O id do nível de nome `nome` no arquivo exportado (aceita a tabela como objeto ou como lista).
function idDoNivel(exportado, nome) {
  const niveis = exportado.niveis ?? {};
  const pares = Array.isArray(niveis) ? niveis.map((n) => [n.id, n]) : Object.entries(niveis);
  return pares.find(([, n]) => n.nome === nome)?.[0];
}

// Dois dedos que se afastam no meio da folha: a planta amplia, sem desenhar.
async function pinçarParaFora(pagina) {
  const meio = await meioDaFolha(pagina);
  await enviar(pagina, [
    { t: 'pointerdown', id: 21, tipo: 'touch', x: meio[0] - 30, y: meio[1] },
    { t: 'pointerdown', id: 22, tipo: 'touch', x: meio[0] + 30, y: meio[1] },
  ]);
  await enviar(pagina, [{ t: 'pointermove', id: 22, tipo: 'touch', x: meio[0] + 160, y: meio[1] }]);
  await enviar(pagina, [
    { t: 'pointerup', id: 21, tipo: 'touch', x: meio[0] - 30, y: meio[1] },
    { t: 'pointerup', id: 22, tipo: 'touch', x: meio[0] + 160, y: meio[1] },
  ]);
  await pagina.waitForTimeout(200);
}

// Uma sala com a divisória, e um rabisco sobre ela. Apagar a divisória leva o cômodo 2 junto, então o rabisco
// pergunta (C5: pergunta só quando algo sai junto), e o "Era parede" fica no painel da pergunta.
async function divisoriaApagadaComEraParede(pagina) {
  await salaComDivisoria(pagina, { divisoria: true });
  await tracar(pagina, rabisco([0, -1000], [0, -600], [1, 0], 300), { id: 2 });
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 }).catch(() => {});
  const frases = await pagina.$$eval('section[aria-label="Confirmar apagar"] .painel-frase', (els) => els.map((e) => e.textContent));
  confere(frases.includes('O Cômodo 2 deixa de existir.'), `(C3) o rabisco sobre a divisória pergunta: o cômodo 2 sai junto (${JSON.stringify(frases)})`);
}
const botaoEraParedeDoPainel = (pagina) =>
  pagina.locator('section[aria-label="Confirmar apagar"]').getByRole('button', { name: 'Era parede', exact: true });

// O arco é o espelhado do que ficaria dentro da sala: a corda (900 mm) passa 50 mm de cada ponta da parede (800 mm,
// de y -1000 a -200), então o gesto é recusado. Com paraMais, o ápice cai do lado da normal positiva (x = -1270);
// o arco do outro lado (paraMais false) teria o ápice em x = -730. "Era parede" não recria a corda nem um arco
// ideal: usa o traço original que o gesto desenhou, com a tolerância e o encaixe do momento, e cria as paredes dele.
await bloco('S1 Era parede da recusa cria as paredes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa-era');
  await salaComDivisoria(pagina, { divisoria: false });
  await tracar(pagina, [[-1000, -1000], [-1000, -200]]);
  const com = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, arcoEntre([-1000, -1050], [-1000, -150], 270, true), { id: 2 });
  confere(await esperarAvisoDaFolha(pagina, 'não cabe nesse trecho'), '(S1) o arco que não cabe é recusado com a frase');
  await botaoEraParede(pagina).click();
  await pagina.waitForTimeout(300);
  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depois.aberturas === 0 && depois.paredes > com.paredes, `(S1) "Era parede" da recusa cria as paredes e nenhuma porta (${JSON.stringify(com)} -> ${JSON.stringify(depois)})`);
  confere((await botaoEraParede(pagina).count()) === 0, '(S1) depois do Era parede o botão some');
});

await bloco('S7 dois toques rápidos em "Era parede" são um passo só', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dois-toques');
  await salaComDivisoria(pagina, { divisoria: false });
  const antes = contagemDoArquivo(await exportarProjeto(pagina));
  await tracar(pagina, ARCO_PORTA_DENTRO());
  await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.');
  await fecharPainelDaAbertura(pagina);
  await pagina.evaluate(() => {
    const botao = [...document.querySelectorAll('.faixa-acao')].find((e) => e.textContent.trim() === 'Era parede');
    botao?.click();
    botao?.click();
  });
  await pagina.waitForTimeout(300);
  const depois = contagemDoArquivo(await exportarProjeto(pagina));
  confere(depois.aberturas === 0 && depois.paredes > antes.paredes, `(S7) dois toques: a porta sai e as paredes entram (${JSON.stringify(antes)} -> ${JSON.stringify(depois)})`);
  await desfazer(pagina);
  confere(mesmaContagem(contagemDoArquivo(await exportarProjeto(pagina)), antes), '(S7) um Desfazer depois dos dois toques volta à sala: não houve segundo passo');
});

await bloco('S7 gesto em outra janela só leitura: o aviso, e nada muda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'So-leitura-gesto');
  await salaComDivisoria(pagina, { divisoria: false });
  await pagina.getByRole('button', { name: /^Salvar/ }).click();
  await esperarRodape(pagina, 'Guardado só aqui');
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("So-leitura-gesto")') })
    .getByRole('button', { name: /^Abrir$/ })
    .click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await outra.waitForSelector('svg.folha');
  const antes = await paredesDoArquivo(pagina);
  await tracar(outra, ARCO_PORTA_DENTRO(), { tipo: 'pen', id: 6 });
  confere(await esperarAvisoDaFolha(outra, 'só leitura'), '(S7) o gesto em só leitura mostra o aviso de só leitura');
  confere((await outra.locator('.faixa-acao', { hasText: 'Era parede' }).count()) === 0, '(S7) o gesto em só leitura não oferece "Era parede"');
  confere(JSON.stringify(await paredesDoArquivo(pagina)) === JSON.stringify(antes), '(S7) o gesto em só leitura não muda o projeto');
});

await bloco('S3 S5 S6 ajuda: o rabisco com vaivém, Esc fecha, a dica da folha vazia sai com o painel', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Ajuda-esc');
  await pagina.waitForSelector('p.dica-folha', { timeout: 20_000 });
  await abrirComoDesenhar(pagina);
  confere((await pagina.locator('p.dica-folha').count()) === 0, '(S6) com a ajuda aberta, a dica da folha vazia sai');
  const linhas = await pagina.$$eval('section[aria-label="Como desenhar"] .ajuda-linha p', (els) => els.map((e) => e.textContent));
  confere(linhas.includes('Rabisco (vaivém, 5 passadas ou mais) sobre a parede ou a abertura: apaga.'), `(S3) a ajuda diz o vaivém de 5 passadas (${JSON.stringify(linhas)})`);
  await pagina.keyboard.press('Escape');
  const fechou = await pagina.waitForSelector('section[aria-label="Como desenhar"]', { state: 'detached', timeout: 5_000 }).then(() => true, () => false);
  confere(fechou, '(S5) Esc fecha a ajuda');
  confere(await pagina.waitForSelector('p.dica-folha', { timeout: 5_000 }).then(() => true, () => false), '(S6) fechada a ajuda, a dica da folha vazia volta');
});

await bloco('C3 Era parede depois de zoom: a mesma parede que sairia sem o zoom', async (contexto, erros) => {
  const resultado = async (nome, comZoom) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, nome);
    await divisoriaApagadaComEraParede(pagina);
    const antes = await camera(pagina);
    if (comZoom) await pinçarParaFora(pagina);
    if (comZoom) {
      const depois = await camera(pagina);
      confere(depois.a > antes.a * 1.2, `(C3) o zoom mudou (${antes.a.toFixed(3)} -> ${depois.a.toFixed(3)})`);
    }
    await botaoEraParedeDoPainel(pagina).click();
    await pagina.waitForTimeout(300);
    return paredesDoArquivo(pagina);
  };
  const semZoom = await resultado('Zoom-sem', false);
  const comZoom = await resultado('Zoom-com', true);
  confere(semZoom.length > 0, `(C3) o Era parede cria paredes (${semZoom.length})`);
  confere(JSON.stringify(comZoom) === JSON.stringify(semZoom), `(C3) com zoom entre o gesto e o Era parede, as mesmas paredes saem (${semZoom.length} e ${comZoom.length})`);
});

await bloco('C3 trocar de nível tira o "Era parede"', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const DOIS = await readFile(join(AQUI, 'dados', 'dois-niveis.axarq'));
  await pagina.setInputFiles('input[type=file]', [arquivo('dois-niveis.axarq', DOIS)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("dois-niveis")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const exportado = await exportarProjeto(pagina);
  const terreo = idDoNivel(exportado, 'Térreo');
  // A parede leva o nível pelo ambiente (o arquivo não grava o nível na parede).
  const nivelDaParede = (w) => w.nivel ?? exportado.ambientes?.[w.ambiente]?.nivel;
  const parede = Object.values(exportado.paredes).find(
    (w) => nivelDaParede(w) === terreo && Math.hypot(w.fim.x - w.inicio.x, w.fim.y - w.inicio.y) >= 1000,
  );
  confere(Boolean(parede), '(C3) o Térreo tem uma parede de 1 m ou mais para o rabisco');
  if (!parede) return;
  const tamanho = Math.hypot(parede.fim.x - parede.inicio.x, parede.fim.y - parede.inicio.y);
  const u = [(parede.fim.x - parede.inicio.x) / tamanho, (parede.fim.y - parede.inicio.y) / tamanho];
  const meio = [(parede.inicio.x + parede.fim.x) / 2, (parede.inicio.y + parede.fim.y) / 2];
  await tracar(pagina, rabisco([meio[0] - u[0] * 300, meio[1] - u[1] * 300], [meio[0] + u[0] * 300, meio[1] + u[1] * 300], [-u[1], u[0]], 300), { id: 2 });
  // O rabisco ou apaga a parede ou pergunta (se algo sai junto): nos dois casos, o "Era parede" está na tela.
  await pagina.waitForSelector('section[aria-label="Confirmar apagar"], .faixa-folha', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.getByRole('button', { name: 'Era parede', exact: true }).count()) === 1, '(C3) no Térreo, o gesto de apagar oferece "Era parede"');
  await pagina.locator('label.rotulo-campo select.campo').selectOption({ label: 'Superior' });
  await pagina.waitForTimeout(300);
  confere((await pagina.getByRole('button', { name: 'Era parede', exact: true }).count()) === 0, '(C3) trocar de nível tira o "Era parede"');
});

await bloco('C4 apagar pela parede direita: o painel abre do lado oposto ao traço', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Parede-direita');
  await salaComDivisoria(pagina, { divisoria: false });
  await tracar(pagina, arcoEntre([2000, -450], [2000, 450], 270, true));
  await esperarAvisoDaFolha(pagina, 'Porta de 900 mm.');
  await fecharPainelDaAbertura(pagina);
  await tracar(pagina, rabisco([2000, -1000], [2000, -600], [1, 0], 300), { id: 2 });
  const painel = await pagina.waitForSelector('section[aria-label="Confirmar apagar"]', { timeout: 5_000 }).then(
    () => pagina.locator('section[aria-label="Confirmar apagar"]').boundingBox(),
    () => null,
  );
  confere(painel !== null, '(C4) o rabisco na parede direita, com porta, pergunta antes de apagar');
  const folhaDaC4 = await pagina.locator('svg.folha').boundingBox();
  confere(painel !== null && folhaDaC4 !== null && painel.x >= folhaDaC4.x + folhaDaC4.width, `(C4) deitado (1180 x 820), o painel abre inteiro à direita da folha (painel em ${Math.round(painel?.x ?? 0)}, folha até ${Math.round((folhaDaC4?.x ?? 0) + (folhaDaC4?.width ?? 0))})`);
});

await bloco('C1 reforço da divisória, na mesma linha, não a apaga', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Reforco-divisoria');
  await salaComDivisoria(pagina, { divisoria: true });
  const antes = await exportarProjeto(pagina);
  const divisoria = Object.entries(antes.paredes).find(([, w]) => Math.abs(w.inicio.x) < 1 && Math.abs(w.fim.x) < 1);
  confere(Boolean(divisoria), '(C1) a sala tem a divisória de x = 0');
  // Sete passadas sobre a mesma linha da divisória: atravessam sempre no mesmo lugar, e não apagam.
  await tracar(pagina, rabisco([0, -800], [0, -800], [1, 0], 300), { id: 2 });
  await pagina.waitForTimeout(300);
  confere(!(await avisoDaFolha(pagina))?.includes('apagada.'), '(C1) o reforço não apaga nada');
  confere((await pagina.locator('section[aria-label="Confirmar apagar"]').count()) === 0, '(C1) o reforço não abre a pergunta de apagar');
  const depois = await exportarProjeto(pagina);
  confere(Boolean(divisoria) && Boolean(depois.paredes[divisoria[0]]), '(C1) a divisória reforçada continua no projeto, com o mesmo id');
});

// ---------------------------------------------------------------------------------------------------------
// P0 (croqui): a situação de cada cota (estimada, calculada, conferida), o contador "Faltam N medidas", a
// próxima medida que abre sozinha depois de confirmar (com "Cancelar" para parar) e a medida que sai da folha.
//  (1) estimada, calculada e contador; (2) confirmar abre a próxima, e desfazer; (3) sem travar não pula;
//  (4) dois cômodos: acaba um antes de ir ao outro; (5) próxima fora da folha; (6) contador: tamanho, lugar,
//  toque e só leitura, nas duas orientações.
// ---------------------------------------------------------------------------------------------------------

// A situação de cada cota da folha, na ordem da folha: classes, posição do texto (px) e x em mm.
async function situacoesDasCotas(pagina) {
  const cam = await camera(pagina);
  const itens = await pagina.$$eval('g.cotas g.cota', (els) =>
    els.map((e) => {
      const texto = e.querySelector('text.cota-valor') ?? e;
      const r = texto.getBoundingClientRect();
      return { classe: e.getAttribute('class') ?? '', x: r.x + r.width / 2, y: r.y + r.height / 2 };
    }),
  );
  return itens.map((i, indice) => ({
    indice,
    estimada: i.classe.includes('cota-estimada'),
    calculada: i.classe.includes('cota-calculada'),
    travada: i.classe.includes('cota-travada'),
    emEdicao: i.classe.includes('cota-edicao'),
    x: i.x,
    y: i.y,
    xmm: (i.x - cam.esquerda - cam.e) / cam.a,
  }));
}

// De que lado da divisória (x = 0, em mm) fica a cota: a da esquerda, a da direita, ou o meio (a própria divisória).
const ladoDaCota = (xmm) => (xmm < -500 ? 'esq' : xmm > 500 ? 'dir' : 'meio');

// O contador da folha: o texto e se o botão está desligado; `null` se a folha não tem contador.
async function contadorDaFolha(pagina) {
  const botao = pagina.locator('button.contador-medidas');
  if ((await botao.count()) === 0) return null;
  return { texto: (await botao.innerText()).trim(), desligado: await botao.isDisabled() };
}

// Espera o contador mostrar `texto`; devolve se mostra.
async function esperarContador(pagina, texto, limiteMs = 5_000) {
  await pagina.waitForFunction((t) => document.querySelector('button.contador-medidas')?.textContent.trim() === t, texto, { timeout: limiteMs }).catch(() => {});
  return (await contadorDaFolha(pagina))?.texto === texto;
}

const painelDeMedida = (pagina) => pagina.locator('section[aria-label="Corrigir medida"]');

// Uma caixa (px) dentro da folha (com 1 px de folga), e duas caixas que se cruzam.
const dentroDaFolha = (caixa, folha) =>
  caixa.x >= folha.x - 1 && caixa.y >= folha.y - 1 && caixa.x + caixa.width <= folha.x + folha.width + 1 && caixa.y + caixa.height <= folha.y + folha.height + 1;
const sobrepoe = (a, b) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

await bloco('P0 estimada, calculada e contador', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-estimada');
  await salaComDivisoria(pagina, { divisoria: false });
  const inicio = await situacoesDasCotas(pagina);
  confere(inicio.length === 4 && inicio.every((c) => c.estimada), `P0 a sala de 4 x 3 m tem 4 cotas, todas estimadas (${inicio.length}, ${inicio.filter((c) => c.estimada).length} estimadas)`);
  const estilo = await pagina.$eval('g.cota.cota-estimada', (e) => {
    const linha = getComputedStyle(e.querySelector('.cota-linha'));
    const valor = getComputedStyle(e.querySelector('.cota-valor'));
    return { traco: linha.stroke, tracejado: linha.strokeDasharray, texto: valor.fill };
  });
  confere(estilo.traco === 'rgb(125, 142, 145)' && estilo.texto === 'rgb(95, 113, 117)', `P0 a estimada sai em cinza (traço ${estilo.traco}, texto ${estilo.texto})`);
  confere(estilo.tracejado === 'none', `P0 a estimada sai em linha cheia (stroke-dasharray ${estilo.tracejado})`);
  confere(JSON.stringify(await contadorDaFolha(pagina)) === JSON.stringify({ texto: 'Faltam 4 medidas', desligado: false }), 'P0 o contador diz "Faltam 4 medidas" e está ligado');
  await capturar(pagina, 'p0-estimadas.png');
  // Confirma uma com o valor que está lá: a oposta fica calculada, e sobram duas estimadas.
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  await aplicarMedida(pagina);
  const depois = await situacoesDasCotas(pagina);
  const conta = (campo) => depois.filter((c) => c[campo]).length;
  confere(conta('travada') === 1 && conta('calculada') === 1 && conta('estimada') === 2, `P0 confirmada uma: 1 conferida, 1 calculada e 2 estimadas (${conta('travada')}, ${conta('calculada')}, ${conta('estimada')})`);
  confere(await esperarContador(pagina, 'Faltam 2 medidas'), 'P0 confirmada uma: o contador diz "Faltam 2 medidas"');
});

await bloco('P0 confirmar abre a próxima, e desfazer volta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-proxima');
  await salaComDivisoria(pagina, { divisoria: false });
  const [primeira] = await valoresDasCotas(pagina);
  await abrirCota(pagina, primeira);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('g.cotas g.cota.cota-edicao', { timeout: 5_000 });
  const depois = await situacoesDasCotas(pagina);
  const proxima = depois.find((c) => c.emEdicao);
  confere((await painelDeMedida(pagina).count()) === 1 && proxima !== undefined && proxima.indice !== 0 && proxima.estimada, `P0 confirmar abre a próxima: o painel segue com outra cota estimada (cota ${proxima?.indice})`);
  confere(depois[0].travada, 'P0 a cota confirmada ficou conferida');
  confere(depois.filter((c) => c.calculada).length === 1 && depois.filter((c) => c.estimada).length === 2, 'P0 na próxima: 1 calculada e 2 estimadas');
  confere(await esperarContador(pagina, 'Faltam 2 medidas'), 'P0 na próxima: o contador diz "Faltam 2 medidas"');
  await capturar(pagina, 'p0-conferida-calculada-proxima.png');
  // Confirma a segunda: não há próxima, o painel fecha, e a faixa e o contador dizem que acabou. A próxima abriu
  // sozinha: o "Aplicar" espera 600 ms (um toque antes de 500 ms não vale, P0).
  await pagina.waitForTimeout(600);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
  confere((await painelDeMedida(pagina).count()) === 0, 'P0 confirmar a última: o painel fecha, sem próxima');
  confere(await esperarAvisoDaFolha(pagina, 'Todas as medidas foram conferidas.'), 'P0 confirmar a última: a faixa diz "Todas as medidas foram conferidas."');
  confere(await esperarContador(pagina, 'Medidas conferidas'), 'P0 confirmar a última: o contador diz "Medidas conferidas"');
  confere((await contadorDaFolha(pagina))?.desligado === true, 'P0 com tudo conferido, o contador fica desligado');
  await capturar(pagina, 'p0-tudo-conferido.png');
  // Desfazer é um passo só: a segunda confirmação volta de uma vez.
  await pagina.getByRole('button', { name: /^Desfazer/ }).click();
  confere(await esperarContador(pagina, 'Faltam 2 medidas'), 'P0 desfazer volta a "Faltam 2 medidas" (um passo só)');
});

await bloco('P0 sem travar não pula', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-sem-travar');
  await salaComDivisoria(pagina, { divisoria: false });
  const antes = await contadorDaFolha(pagina);
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  await pagina.getByRole('checkbox', { name: 'Travar esta medida' }).uncheck();
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  confere((await painelDeMedida(pagina).count()) === 0, 'P0 sem travar: o painel fecha e a próxima não abre');
  confere(JSON.stringify(await contadorDaFolha(pagina)) === JSON.stringify(antes), `P0 sem travar: o contador não muda (${JSON.stringify(antes)})`);
  confere((await valoresDasCotas(pagina)).includes('3250'), 'P0 sem travar: a medida mudou para 3250');
  confere((await situacoesDasCotas(pagina)).filter((c) => c.estimada).length === 4, 'P0 sem travar: as quatro continuam estimadas');
});

await bloco('P0 dois cômodos: acaba um cômodo antes de ir ao outro', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-dois-comodos');
  await salaComDivisoria(pagina, { divisoria: true });
  const inicial = await situacoesDasCotas(pagina);
  const primeira = inicial.find((c) => c.estimada && ladoDaCota(c.xmm) === 'esq');
  confere(primeira !== undefined, 'P0 dois cômodos: a sala tem uma cota estimada no cômodo da esquerda');
  if (!primeira) return;
  await tocarPx(pagina, primeira.x, primeira.y);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  const lados = [];
  let trocas = 0;
  let pendenteAoTrocar = false;
  let anterior = null;
  for (let passo = 0; passo < 20; passo++) {
    if ((await painelDeMedida(pagina).count()) === 0) break;
    const cotas = await situacoesDasCotas(pagina);
    const atual = cotas.find((c) => c.emEdicao);
    if (!atual) break;
    const lado = ladoDaCota(atual.xmm);
    if (lado !== 'meio') {
      if (anterior !== null && lado !== anterior) {
        trocas++;
        if (cotas.some((c) => c.estimada && ladoDaCota(c.xmm) === anterior)) pendenteAoTrocar = true;
      }
      anterior = lado;
    }
    lados.push(lado);
    // Cada próxima abriu sozinha: o "Aplicar" espera 600 ms (P0).
    await pagina.waitForTimeout(600);
    await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
    await pagina.waitForTimeout(400);
  }
  confere(trocas === 1 && !pendenteAoTrocar && lados.includes('esq') && lados.includes('dir'), `P0 dois cômodos: a próxima fica no cômodo até acabar (lados ${lados.join(' ')}; trocas ${trocas}; saiu com pendência: ${pendenteAoTrocar})`);
  confere((await painelDeMedida(pagina).count()) === 0, 'P0 dois cômodos: ao confirmar a última, o painel fecha');
  confere(await esperarContador(pagina, 'Medidas conferidas'), 'P0 dois cômodos: no fim, o contador diz "Medidas conferidas"');
});

// Bloco 5 do P0: a próxima medida que sai da folha. Roda deitada (1180 x 820) e em pé (820 x 1180): nas duas, a
// cota em edição fica inteira na folha e o valor não cruza o painel.
async function proximaForaDaFolha(contexto, erros, { largura, altura, nome, captura }) {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setViewportSize({ width: largura, height: altura });
  await pagina.waitForTimeout(300);
  await novoProjeto(pagina, nome);
  await salaComDivisoria(pagina, { divisoria: false });
  await ampliar(pagina);
  await pagina.waitForTimeout(300);
  // Com o zoom, a folha mostra só o miolo da sala: as cotas dos lados ficam fora dela. Tenta cada cota estimada
  // (a que o toque não abre o painel é pulada). Confirma uma; se a próxima não sai da folha, cancela a próxima,
  // desfaz a confirmação e tenta a seguinte: a folha volta ao ponto de partida, e a câmera só muda quando a
  // próxima não cabe.
  let reenquadrou = false;
  const estimadas = (await situacoesDasCotas(pagina)).filter((c) => c.estimada);
  for (const cota of estimadas) {
    await tocarPx(pagina, cota.x, cota.y);
    const abriu = await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 3_000 }).then(() => true, () => false);
    if (!abriu) continue;
    const antes = await transformacaoDaCamera(pagina);
    await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
    await pagina.waitForTimeout(500);
    const depois = await transformacaoDaCamera(pagina);
    console.log(`  P0 fora da folha: a cota ${cota.indice} confirmada, a câmera ${depois === antes ? 'não mudou' : 'mudou'}`);
    if (depois !== antes && (await painelDeMedida(pagina).count()) > 0) {
      reenquadrou = true;
      const folha = await pagina.locator('svg.folha').boundingBox();
      const caixa = await pagina.locator('g.cota.cota-edicao').first().boundingBox();
      const painel = await painelDeMedida(pagina).boundingBox();
      confere(caixa !== null && folha !== null && dentroDaFolha(caixa, folha), `P0 a próxima, que estava fora, aparece inteira na folha (${JSON.stringify(caixa)} em ${JSON.stringify(folha)})`);
      // O que se lê e se toca é o valor. O traço da cota pode passar debaixo do painel (ele é mais comprido que a
      // parte da folha que sobra ao lado): o que o teste exige é que o valor não fique debaixo dele.
      const valor = await pagina.locator('g.cota.cota-edicao text.cota-valor').first().boundingBox();
      confere(valor !== null && painel !== null && !sobrepoe(valor, painel), `P0 o painel não cobre o valor da cota em edição (valor ${JSON.stringify(valor)}, painel ${JSON.stringify(painel)})`);
      await capturar(pagina, captura);
      break;
    }
    if ((await painelDeMedida(pagina).count()) > 0) {
      await painelDeMedida(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
      await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
    }
    await pagina.getByRole('button', { name: /^Desfazer/ }).click();
    await pagina.waitForTimeout(300);
  }
  confere(reenquadrou, `P0 ${largura} x ${altura}: a próxima saiu da folha e a câmera mudou (o caso foi exercido)`);
}

await bloco('P0 próxima fora da folha: a câmera a traz, e o painel não a cobre', (contexto, erros) =>
  proximaForaDaFolha(contexto, erros, { largura: 1180, altura: 820, nome: 'P0-fora-da-folha', captura: 'p0-proxima-fora-da-folha.png' }),
);
await bloco('P0 próxima fora da folha em pé: a cota inteira na folha, o valor fora do painel', (contexto, erros) =>
  proximaForaDaFolha(contexto, erros, { largura: 820, altura: 1180, nome: 'P0-fora-em-pe', captura: 'p0-proxima-em-pe.png' }),
);

await bloco('P0 contador: tamanho, lugar, toque e só leitura', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-contador');
  await salaComDivisoria(pagina, { divisoria: false });
  for (const [rotulo, largura, altura] of [['1180 x 820', 1180, 820], ['820 x 1180 (em pé)', 820, 1180]]) {
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(300);
    await ajustar(pagina);
    await pagina.waitForTimeout(300);
    const botao = await pagina.locator('button.contador-medidas').boundingBox();
    confere(botao !== null && botao.height >= 44, `P0 contador ${rotulo}: tem 44 px ou mais de altura (${botao?.height.toFixed(0)})`);
    if (largura === 820) await capturar(pagina, 'p0-retrato-contador.png');
    const estimadas = (await situacoesDasCotas(pagina)).filter((c) => c.estimada);
    const ultima = estimadas[estimadas.length - 1];
    await tocarPx(pagina, ultima.x, ultima.y);
    await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
    const painel = await painelDeMedida(pagina).boundingBox();
    const botaoComPainel = await pagina.locator('button.contador-medidas').boundingBox();
    confere(botaoComPainel !== null && painel !== null && !sobrepoe(botaoComPainel, painel), `P0 contador ${rotulo}: não cruza o painel aberto (contador ${JSON.stringify(botaoComPainel)}, painel ${JSON.stringify(painel)})`);
    await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
    await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
    const primeira = (await situacoesDasCotas(pagina)).find((c) => c.estimada);
    await pagina.locator('button.contador-medidas').click();
    await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
    const emEdicao = (await situacoesDasCotas(pagina)).find((c) => c.emEdicao);
    confere(primeira !== undefined && emEdicao?.indice === primeira.indice, `P0 contador ${rotulo}: tocar nele abre a primeira que falta (cota ${emEdicao?.indice}, esperada ${primeira?.indice})`);
    await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
    await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 }).catch(() => {});
  }
  // O contador abre a primeira que falta e tira o foco de si: o teclado físico digita no painel, e o Enter aplica.
  // Sem tirar o foco, o Enter clicaria no contador de novo e apagaria o que foi digitado.
  await pagina.locator('button.contador-medidas').click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await pagina.keyboard.type('3250');
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(300);
  confere((await valoresDasCotas(pagina)).includes('3250'), 'P0 contador: tocar nele, digitar 3250 pelo teclado físico e Enter faz a medida virar 3250');
  await fecharProximaMedida(pagina);
  // Outra janela deste iPad, só leitura: o contador mostra o aviso e nada abre.
  await pagina.getByRole('button', { name: 'Salvar', exact: false }).first().click().catch(() => {});
  await esperarRodape(pagina, 'Guardado só aqui').catch(() => {});
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("P0-contador")') }).getByRole('button', { name: /^Abrir$/ }).click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await outra.waitForSelector('svg.folha');
  await outra.waitForSelector('button.contador-medidas', { timeout: 10_000 });
  await outra.locator('button.contador-medidas').click();
  confere((await outra.locator('section[aria-label="Corrigir medida"]').count()) === 0, 'P0 só leitura: o contador não abre o painel');
  confere(await esperarAvisoDaFolha(outra, 'só leitura'), 'P0 só leitura: o contador mostra o aviso de só leitura');
  await outra.close();
});

await bloco('P0 toque duplo não confirma a próxima', async (contexto, erros) => {
  let pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-toque-duplo');
  await salaComDivisoria(pagina, { divisoria: false });
  const [primeira] = await valoresDasCotas(pagina);
  await abrirCota(pagina, primeira);
  // Dois toques seguidos em "Aplicar" (cada um acha o botão no momento do toque): o segundo cai no "Aplicar" da
  // próxima, que acabou de abrir sozinha, e não confirma.
  const aplicar = pagina.getByRole('button', { name: 'Aplicar', exact: true });
  await aplicar.click();
  await aplicar.click();
  await pagina.waitForTimeout(300);
  const depois = await situacoesDasCotas(pagina);
  const conta = (campo) => depois.filter((c) => c[campo]).length;
  confere(conta('travada') === 1 && conta('calculada') === 1 && conta('estimada') === 2, `P0 toque duplo: 1 conferida, 1 calculada e 2 estimadas (${conta('travada')}, ${conta('calculada')}, ${conta('estimada')})`);
  confere((await painelDeMedida(pagina).count()) === 1, 'P0 toque duplo: o painel segue aberto na próxima');
  confere(await esperarContador(pagina, 'Faltam 2 medidas'), 'P0 toque duplo: o contador diz "Faltam 2 medidas"');
  // Depois de 700 ms, um "Aplicar" vale: a próxima é confirmada.
  await pagina.waitForTimeout(700);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  confere(await esperarContador(pagina, 'Medidas conferidas'), 'P0 toque duplo: depois dos 700 ms, o "Aplicar" vale e o contador diz "Medidas conferidas"');

  // Uma cota da metade direita da folha (o painel vai à esquerda). `toque`: 'duplo' (dblclick em "Aplicar"),
  // 'um' (um toque), ou 'contador' (um toque em "Aplicar", e o segundo toque cai no contador, que a próxima deixa
  // a descoberto ao abrir do outro lado; depois, uma sonda de "Aplicar" dentro da espera de 500 ms).
  async function abreAPartirDaDireita(nome, toque) {
    const sala = await paginaNova(contexto, erros);
    await novoProjeto(sala, nome);
    await salaComDivisoria(sala, { divisoria: false });
    const folha = await sala.locator('svg.folha').boundingBox();
    const direita = (await situacoesDasCotas(sala)).find((c) => c.estimada && c.x > folha.x + folha.width / 2);
    confere(direita !== undefined, `P0 toque duplo no contador (${nome}): a sala tem uma cota estimada na metade direita`);
    if (!direita) return null;
    await tocarPx(sala, direita.x, direita.y);
    await sala.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
    const aplicar = sala.getByRole('button', { name: 'Aplicar', exact: true });
    if (toque === 'duplo') await aplicar.dblclick();
    else await aplicar.click();
    if (toque === 'contador') {
      await sala.locator('button.contador-medidas').click();
      await aplicar.click();
    }
    await sala.waitForTimeout(300);
    const depois = await situacoesDasCotas(sala);
    return {
      travadas: depois.filter((c) => c.travada).length,
      emEdicao: depois.find((c) => c.emEdicao)?.indice ?? null,
      painel: await painelDeMedida(sala).count(),
    };
  }
  const comDuplo = await abreAPartirDaDireita('P0-duplo-no-contador-a', 'duplo');
  const comUm = await abreAPartirDaDireita('P0-duplo-no-contador-b', 'um');
  if (comDuplo && comUm) {
    confere(comDuplo.travadas === 1, `P0 toque duplo na metade direita: 1 medida conferida (${comDuplo.travadas})`);
    confere(comDuplo.emEdicao !== null && comDuplo.emEdicao === comUm.emEdicao, `P0 toque duplo na metade direita: a medida em edição é a mesma que abre com um toque (${comDuplo.emEdicao}, ${comUm.emEdicao})`);
    confere(comDuplo.painel === 1 && comUm.painel === 1, 'P0 toque duplo na metade direita: o painel segue aberto na próxima');
  }
  // O dblclick cai no centro do "Aplicar", que fica acima do contador: esse toque duplo não o alcança (o caso real
  // do segundo toque no contador é o da sala seguinte).
  const noContador = await abreAPartirDaDireita('P0-segundo-toque-no-contador', 'contador');
  if (comUm && noContador) {
    confere(noContador.travadas === 1, `P0 segundo toque no contador, logo depois da próxima: não confirma nada (${noContador.travadas} conferida(s))`);
    confere(noContador.emEdicao === comUm.emEdicao && noContador.painel === 1, `P0 segundo toque no contador: a próxima segue a mesma, com o painel aberto (${noContador.emEdicao}, ${comUm.emEdicao})`);
  }

  // Enter segurado, em outra sala: a primeira tecla confirma. Depois de 700 ms (fora da espera de 500 ms), as
  // repetições que o Playwright marca (sem o up entre elas) não confirmam a próxima: é o `ev.repeat()` que as barra.
  pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-enter-repetido');
  await salaComDivisoria(pagina, { divisoria: false });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  await pagina.keyboard.down('Enter');
  await pagina.waitForTimeout(700);
  for (let i = 0; i < 4; i++) {
    await pagina.keyboard.down('Enter');
    await pagina.waitForTimeout(100);
  }
  await pagina.keyboard.up('Enter');
  await pagina.waitForTimeout(300);
  const apos = await situacoesDasCotas(pagina);
  confere(apos.filter((c) => c.travada).length === 1, `P0 Enter segurado: só 1 medida conferida (${apos.filter((c) => c.travada).length})`);
  await capturar(pagina, 'p0-toque-duplo.png');
});

// Toca na cota de parede solta (eixo): o texto dela é "1997 eixo", então `abrirCota` por valor não casa.
async function tocarCotaDeEixo(pagina) {
  const caixa = await pagina.locator('g.cotas g.cota text.cota-valor', { hasText: 'eixo' }).first().boundingBox();
  if (!caixa) throw new Error('a cota de parede solta não está na folha');
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
}

await bloco('P0 parede solta: nada a confirmar e a faixa diz por quê', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-parede-solta');
  await salaComDivisoria(pagina, { divisoria: false });
  // Uma parede solta, fora da sala: sem cômodo, a medida dela vale, mas não se trava.
  await tracar(pagina, [[3000, -1000], [3000, 1000]], { id: 2 });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  const inicio = await situacoesDasCotas(pagina);
  confere(inicio.length === 5 && inicio.every((c) => c.estimada), `P0 parede solta: 4 cotas da sala e 1 da parede, todas estimadas (${inicio.length})`);
  confere(await esperarContador(pagina, 'Faltam 4 medidas'), 'P0 parede solta: o contador conta só as da sala ("Faltam 4 medidas")');
  // Confirma a sala: duas confirmações bastam. Cada próxima abre sozinha, e o "Aplicar" espera 600 ms.
  // A medida lida pela folha pode diferir da do projeto em 1 mm (o traço tem tremor): pega a que a folha mostra.
  const [primeira] = (await valoresDasCotas(pagina)).filter((v) => !v.includes('eixo'));
  await abrirCota(pagina, primeira);
  for (let passo = 0; passo < 4 && (await painelDeMedida(pagina).count()) > 0; passo++) {
    await pagina.waitForTimeout(600);
    await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
    await pagina.waitForTimeout(400);
  }
  confere((await painelDeMedida(pagina).count()) === 0, 'P0 parede solta: ao acabar a sala, o painel fecha');
  const fim = await situacoesDasCotas(pagina);
  confere(fim.filter((c) => c.travada).length === 2 && fim.filter((c) => c.estimada).length === 1, `P0 parede solta: 2 conferidas e a parede solta estimada (${fim.filter((c) => c.travada).length}, ${fim.filter((c) => c.estimada).length})`);
  confere(await esperarContador(pagina, 'Nada a confirmar'), 'P0 parede solta: o contador diz "Nada a confirmar"');
  confere((await contadorDaFolha(pagina))?.desligado === true, 'P0 parede solta: o contador fica desligado');
  confere(await esperarAvisoDaFolha(pagina, 'Não falta nenhuma medida para confirmar. As que estão em cinza são de parede solta e não podem ser travadas.'), 'P0 parede solta: a faixa diz a frase longa');
  await capturar(pagina, 'p0-parede-solta.png');
});

await bloco('P0 corrigir travada não pula', async (contexto, erros) => {
  let pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-corrigir-travada');
  await salaComDivisoria(pagina, { divisoria: false });
  // Confirma uma e cancela a próxima: a sequência para ali.
  const [primeira] = await valoresDasCotas(pagina);
  await abrirCota(pagina, primeira);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('g.cotas g.cota.cota-edicao', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { state: 'detached', timeout: 5_000 });
  const antes = await situacoesDasCotas(pagina);
  confere(antes.filter((c) => c.travada).length === 1 && antes.filter((c) => c.estimada).length === 2, `P0 cancelar a próxima: 1 conferida e 2 estimadas (${antes.filter((c) => c.travada).length}, ${antes.filter((c) => c.estimada).length})`);
  // Toca na travada, corrige o valor e aplica: o painel fecha e a próxima NÃO abre (corrigir uma já travada só fecha).
  const travada = antes.find((c) => c.travada);
  await tocarPx(pagina, travada.x, travada.y);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await digitarNoTeclado(pagina, '3250');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  if ((await pagina.locator('.painel-pergunta').count()) > 0) {
    await pagina.getByRole('button', { name: 'Aplicar assim mesmo', exact: true }).click();
  }
  await pagina.waitForTimeout(400);
  confere((await painelDeMedida(pagina).count()) === 0, 'P0 corrigir travada: o painel fecha e a próxima não abre');
  const depois = await situacoesDasCotas(pagina);
  confere((await valoresDasCotas(pagina)).includes('3250'), 'P0 corrigir travada: a medida vira 3250');
  confere(depois.filter((c) => c.estimada).length === 2, `P0 corrigir travada: sobram 2 estimadas (${depois.filter((c) => c.estimada).length})`);

  // Parede solta, com a sala ainda por conferir: corrigir a cota de eixo também só fecha o painel.
  pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'P0-corrigir-solta');
  await salaComDivisoria(pagina, { divisoria: false });
  await tracar(pagina, [[3000, -1000], [3000, 1000]], { id: 2 });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  await tocarCotaDeEixo(pagina);
  await digitarNoTeclado(pagina, '2500');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  confere((await painelDeMedida(pagina).count()) === 0, 'P0 corrigir a parede solta: o painel fecha e a próxima não abre');
  confere(await esperarContador(pagina, 'Faltam 4 medidas'), 'P0 corrigir a parede solta: a sala continua com "Faltam 4 medidas"');
});

// Etapa 2h (contrato A de etapa2h-testes.md): a medida digitada no celular (Salvar, Desfazer e Aplicar), a barra e o
// "Mais" deitados sem rolar, a lista de comandos tocável e a classe `celular` do <body>. Só testes: o código já está pronto.
const AVISO_ANTES_DE_SALVAR = 'Confirme ou cancele a medida antes de salvar.';
const AVISO_CONFIRME_PRIMEIRO = 'Confirme ou cancele a medida primeiro.';

// O botão do cabeçalho do celular cujo nome bate com `nome` (uma regex).
const botaoDoCabecalho = (pagina, nome) => pagina.locator('header.barra-celular').getByRole('button', { name: nome });

// `true` se algum texto com esse trecho está na tela e não escondido.
async function avisoVisivel(pagina, texto) {
  const alvos = pagina.getByText(texto);
  const quantos = await alvos.count();
  for (let i = 0; i < quantos; i++) {
    if (await alvos.nth(i).isVisible()) return true;
  }
  return false;
}

// O texto do painel "Corrigir medida" ("" se ele não está na tela).
const textoDoPainel = (pagina) => painelDeMedida(pagina).innerText({ timeout: 2_000 }).catch(() => '');

// Um toque no centro do elemento chega nele (ou num filho que ele contém): está na janela e nada o cobre.
async function tocavel(localizador) {
  return localizador
    .evaluate((el) => {
      const r = el.getBoundingClientRect();
      const x = r.left + r.width / 2;
      const y = r.top + r.height / 2;
      if (r.width === 0 || r.height === 0 || x < 0 || y < 0 || x > window.innerWidth || y > window.innerHeight) return false;
      const alvo = document.elementFromPoint(x, y);
      return Boolean(alvo) && (alvo === el || el.contains(alvo));
    }, undefined, { timeout: 3_000 })
    .catch(() => false);
}

// O elemento inteiro dentro da janela: nenhuma borda cortada nem fora da tela.
async function inteiroNaJanela(localizador) {
  const r = await localizador.boundingBox({ timeout: 3_000 }).catch(() => null);
  const janela = await localizador.page().evaluate(() => ({ largura: window.innerWidth, altura: window.innerHeight }));
  return Boolean(r) && r.x >= 0 && r.y >= 0 && r.x + r.width <= janela.largura && r.y + r.height <= janela.altura;
}

// Os nomes dos itens (`[nome, localizador]`) que um toque não alcança.
async function naoTocaveis(itens) {
  const fora = [];
  for (const [nome, localizador] of itens) {
    if (!(await tocavel(localizador))) fora.push(nome);
  }
  return fora;
}

// Os itens do cabeçalho do celular: Voltar (a seta, aria "Projetos"), o nome do projeto, Croqui, Planta, 3D, Desfazer, Refazer e Salvar.
function itensDoCabecalho(pagina) {
  const aba = (nome) => pagina.locator('nav.abas').getByRole('tab', { name: nome, exact: true });
  return [
    ['Voltar', pagina.locator('header.barra-celular .projetos-lista')],
    ['nome do projeto', pagina.locator('header.barra-celular .nome-do-projeto')],
    ['Croqui', aba('Croqui')],
    ['Planta', aba('Planta')],
    ['3D', aba('3D')],
    ['Desfazer', botaoDoCabecalho(pagina, /^Desfazer/)],
    ['Refazer', botaoDoCabecalho(pagina, /^Refazer/)],
    ['Salvar', botaoDoCabecalho(pagina, /^Salvar/)],
  ];
}

// Rola o miolo do "Mais" até o item (ele vai ao centro do miolo) e diz se um toque chega nele. Cada item é
// conferido no próprio rolamento: Exportar e Renomear não cabem juntos no miolo deitado.
async function rolarEChegar(localizador) {
  await localizador.evaluate((el) => el.scrollIntoView({ block: 'center' })).catch(() => {});
  return tocavel(localizador);
}

// Medida digitada no celular: Salvar recusa e fica com o aviso, Desfazer não desfaz, Aplicar corrige, e Salvar então grava.
await bloco('celular: medida digitada e cabeçalho', async (contexto, erros) => {
  let pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Medida-celular');
  await ligarDedoPeloMais(pagina);
  await tracar(pagina, RETANGULO, { tipo: 'touch' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Parede').click();
  const paredesAntes = contagemDoArquivo(await exportarProjeto(pagina)).paredes;
  const salvar = () => botaoDoCabecalho(pagina, /^Salvar/);
  const painel = painelDeMedida(pagina);

  // 1. Toque numa cota de 4000 mm e digite 3250 no teclado do painel.
  const cota = await cotaComValorAprox(pagina, 4000);
  confere(Boolean(cota), '(medida celular) a cota de 4000 mm aparece na folha');
  await tocarNaCota(pagina, cota);
  await digitarNoTeclado(pagina, '3250');
  confere((await textoDoPainel(pagina)).includes('3250'), '(medida celular) o 3250 digitado aparece no painel');

  // Salvar com a medida digitada: o painel fica aberto com o número, e o aviso aparece.
  await salvar().click();
  await pagina.waitForTimeout(300);
  confere((await painel.count()) === 1 && (await textoDoPainel(pagina)).includes('3250'), '(medida celular) Salvar com medida digitada deixa o painel aberto, com o 3250');
  confere(await avisoVisivel(pagina, AVISO_ANTES_DE_SALVAR), '(medida celular) Salvar mostra "Confirme ou cancele a medida antes de salvar." visível');
  confere((await salvar().getAttribute('aria-label')) === 'Salvar alterações', '(medida celular) depois do Salvar recusado, o projeto segue com alteração não salva');

  // Desfazer com a medida digitada: o painel e o 3250 continuam, e o aviso é o do Desfazer.
  await botaoDoCabecalho(pagina, /^Desfazer/).click({ timeout: 5_000 });
  await pagina.waitForTimeout(300);
  confere((await painel.count()) === 1 && (await textoDoPainel(pagina)).includes('3250'), '(medida celular) Desfazer com medida digitada mantém o painel e o 3250');
  confere(await avisoVisivel(pagina, AVISO_CONFIRME_PRIMEIRO), '(medida celular) Desfazer mostra "Confirme ou cancele a medida primeiro." visível');

  // Aplicar (e "Aplicar assim mesmo", se a pergunta aparecer): a cota passa a 3250.
  await painel.getByRole('button', { name: 'Aplicar', exact: true }).click();
  if ((await painel.locator('.painel-pergunta').count()) > 0) {
    await painel.getByRole('button', { name: 'Aplicar assim mesmo', exact: true }).click();
  }
  await pagina.waitForTimeout(400);
  confere((await valoresDasCotas(pagina)).includes('3250'), '(medida celular) Aplicar põe a cota em 3250');

  // Salvar agora grava: sem aviso, o botão volta a "Salvar", e o arquivo tem o 3250 e o mesmo número de paredes.
  await salvar().click();
  await pagina.waitForTimeout(300);
  confere(!(await avisoVisivel(pagina, AVISO_ANTES_DE_SALVAR)), '(medida celular) Salvar depois de Aplicar não recusa');
  confere((await salvar().getAttribute('aria-label')) === 'Salvar', '(medida celular) Salvar agora grava: o botão volta a "Salvar"');
  const salvo = await exportarProjeto(pagina);
  confere(contagemDoArquivo(salvo).paredes === paredesAntes, `(medida celular) o número de paredes não muda (${paredesAntes} -> ${contagemDoArquivo(salvo).paredes})`);
  const comprimentos = Object.values(salvo.paredes).map((p) => Math.hypot(p.fim.x - p.inicio.x, p.fim.y - p.inicio.y));
  confere(comprimentos.some((c) => Math.abs(c - 3250) < 1), `(medida celular) o arquivo exportado tem uma parede de 3250 mm (comprimentos: ${JSON.stringify(comprimentos.map(Math.round))})`);

  // 2. Painel recém-aberto, sem digitar: com uma alteração pendente antes, Salvar grava sem recusar.
  await pagina.close();
  pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Medida-sem-digitar');
  await ligarDedoPeloMais(pagina);
  await tracar(pagina, RETANGULO, { tipo: 'touch' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Parede').click();
  await tocarNaCota(pagina, await cotaComValorAprox(pagina, 4000));
  confere((await botaoDoCabecalho(pagina, /^Salvar/).getAttribute('aria-label')) === 'Salvar alterações', '(medida celular, sem digitar) há alteração pendente antes do Salvar');
  await botaoDoCabecalho(pagina, /^Salvar/).click();
  await pagina.waitForTimeout(300);
  confere(!(await avisoVisivel(pagina, AVISO_ANTES_DE_SALVAR)), '(medida celular, sem digitar) o painel recém-aberto não recusa o Salvar');
  confere((await botaoDoCabecalho(pagina, /^Salvar/).getAttribute('aria-label')) === 'Salvar', '(medida celular, sem digitar) Salvar grava: o botão volta a "Salvar"');

  // 3. Porta: um número digitado no painel da porta também recusa o Salvar.
  await pagina.close();
  pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Porta-medida');
  await ligarDedoPeloMais(pagina);
  await tracar(pagina, RETANGULO, { tipo: 'touch' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Porta').click();
  await tracar(pagina, [[-1700, 1500], [-800, 1500]], { tipo: 'touch', id: 3 });
  const painelPorta = pagina.locator('section[aria-label="Porta na parede"]');
  await painelPorta.waitFor({ timeout: 5_000 }).catch(() => {});
  confere((await painelPorta.count()) === 1, '(porta celular) o arraste com Porta abre o painel da porta');
  await digitarNoTeclado(pagina, '850');
  await botaoDoCabecalho(pagina, /^Salvar/).click();
  await pagina.waitForTimeout(300);
  confere((await painelPorta.count()) === 1 && (await painelPorta.innerText()).includes('850'), '(porta celular) Salvar com o 850 digitado deixa o painel da porta aberto');
  confere(await avisoVisivel(pagina, AVISO_ANTES_DE_SALVAR), '(porta celular) o Salvar recusado mostra o aviso visível');
  confere((await botaoDoCabecalho(pagina, /^Salvar/).getAttribute('aria-label')) === 'Salvar alterações', '(porta celular) o projeto segue com alteração não salva');
}, { width: 402, height: 874 });

// Celular deitado sem rolar (874 x 402 e 667 x 375), com a sala: sem rolagem vertical, o cabeçalho inteiro e tocável,
// a folha que não muda ao trocar de ferramenta, o "Mais" com Exportar e Renomear, e o "Corrigir medida" na janela.
for (const { largura, altura } of [{ largura: 874, altura: 402 }, { largura: 667, altura: 375 }, { largura: 874, altura: 350 }]) {
  const rotulo = `(deitado ${largura} x ${altura})`;
  await bloco(`celular: deitado sem rolar ${largura} x ${altura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Deitado-celular');
    await ligarDedoPeloMais(pagina);
    await tracar(pagina, RETANGULO, { tipo: 'touch' });
    await ajustar(pagina);
    await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });

    // 4. Sem rolagem vertical; os itens da barra inteiros na janela, e um toque chega em cada um.
    const semRolagem = await pagina.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1);
    confere(semRolagem, `${rotulo} a página não rola na vertical`);
    const cabecalho = itensDoCabecalho(pagina);
    const foraDaJanela = [];
    for (const [nome, localizador] of cabecalho) {
      if (!(await inteiroNaJanela(localizador))) foraDaJanela.push(nome);
    }
    confere(foraDaJanela.length === 0, `${rotulo} os itens da barra estão inteiros na janela (fora: ${JSON.stringify(foraDaJanela)})`);
    const cobertos = await naoTocaveis(cabecalho);
    confere(cobertos.length === 0, `${rotulo} um toque no centro de cada item da barra chega nele (não chegam: ${JSON.stringify(cobertos)})`);

    // 5. Trocar entre as 6 ferramentas não muda a caixa da folha (0,5 px de tolerância).
    const caixaDaFolha = () =>
      pagina.evaluate(() => {
        const r = document.querySelector('.folha-caixa').getBoundingClientRect();
        return [r.left, r.top, r.width, r.height];
      });
    const caixaAntes = await caixaDaFolha();
    const mudaram = [];
    for (const nome of FERRAMENTAS_DE_BAIXO) {
      await ferramenta(pagina, nome).click();
      const agora = await caixaDaFolha();
      if (agora.some((v, i) => Math.abs(v - caixaAntes[i]) > 0.5)) mudaram.push(nome);
    }
    confere(mudaram.length === 0, `${rotulo} trocar entre as 6 ferramentas não muda a caixa da folha (mudaram: ${JSON.stringify(mudaram)})`);

    // Com os 7 botões de baixo (6b): o texto de cada um cabe; com Selecionar ligada, a página não rola na vertical e a
    // faixa de opções fica inteira na janela.
    const botoesDeBaixo = await pagina.$$eval('.ferramentas-de-baixo button', (els) =>
      els.map((e) => ({ nome: e.getAttribute('aria-label') ?? e.textContent.trim(), cabe: e.scrollWidth <= e.clientWidth })),
    );
    confere(botoesDeBaixo.length === 7, `${rotulo} a barra de baixo tem 7 botões (${botoesDeBaixo.length})`);
    confere(botoesDeBaixo.every((b) => b.cabe), `${rotulo} o texto dos 7 botões de baixo cabe (não cabem: ${JSON.stringify(botoesDeBaixo.filter((b) => !b.cabe).map((b) => b.nome))})`);
    await ferramenta(pagina, 'Selecionar').click();
    const semRolagemComSelecionar = await pagina.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1);
    confere(semRolagemComSelecionar, `${rotulo} com Selecionar ligada, a página não rola na vertical`);
    confere(await inteiroNaJanela(pagina.locator('.opcoes-da-ferramenta').first()), `${rotulo} com Selecionar ligada, a faixa de opções fica inteira na janela`);
    await ferramenta(pagina, 'Parede').click();

    // 6. "Mais" aberto: Voltar, o nome, Croqui, Planta, 3D e Salvar seguem tocáveis; rolando o miolo, Exportar e Renomear também.
    await abrirMais(pagina);
    const mais = pagina.locator('section[aria-label="Mais"]');
    const semDesfazer = cabecalho.filter(([nome]) => nome !== 'Desfazer' && nome !== 'Refazer');
    const cabecalhoComMais = await naoTocaveis(semDesfazer);
    confere(cabecalhoComMais.length === 0, `${rotulo} com o Mais aberto, o cabeçalho segue tocável (não: ${JSON.stringify(cabecalhoComMais)})`);
    const embaixo = [];
    for (const nome of ['Exportar', 'Renomear']) {
      if (!(await rolarEChegar(mais.getByRole('button', { name: nome, exact: true })))) embaixo.push(nome);
    }
    confere(embaixo.length === 0, `${rotulo} com o Mais aberto e o miolo rolado, "Exportar" e "Renomear" são tocáveis (não: ${JSON.stringify(embaixo)})`);
    await fecharMais(pagina);

    // 7. "Corrigir medida" aberto: as 13 teclas, "Aplicar" e "Cancelar" inteiros na janela, sem rolar o miolo.
    // O passo 5 deixa a ferramenta Apagar ligada; com ela, o toque na cota não abre a medida: volta à Parede antes.
    await ferramenta(pagina, 'Parede').click();
    await tocarNaCota(pagina, await cotaComValorAprox(pagina, 4000));
    const painel = painelDeMedida(pagina);
    const miolo = painel.locator('.painel-miolo');
    const caixaMiolo = await miolo.boundingBox();
    const rolavel = await miolo.evaluate((el) => el.scrollHeight > el.clientHeight + 1);
    const teclas = painel.getByRole('group', { name: 'Teclado da medida' }).getByRole('button');
    const quantas = await teclas.count();
    const teclasFora = [];
    for (let i = 0; i < quantas; i++) {
      const tecla = teclas.nth(i);
      const r = await tecla.boundingBox();
      const dentroDoMiolo = Boolean(r && caixaMiolo) && r.x >= caixaMiolo.x - 0.5 && r.y >= caixaMiolo.y - 0.5 && r.x + r.width <= caixaMiolo.x + caixaMiolo.width + 0.5 && r.y + r.height <= caixaMiolo.y + caixaMiolo.height + 0.5;
      if (!dentroDoMiolo || !(await inteiroNaJanela(tecla))) teclasFora.push(await tecla.innerText().catch(() => `#${i}`));
    }
    confere(quantas === 13 && teclasFora.length === 0 && !rolavel, `${rotulo} as 13 teclas do "Corrigir medida" estão inteiras na janela, sem rolar (teclas: ${quantas}, fora: ${JSON.stringify(teclasFora)}, o miolo rola: ${rolavel})`);
    if (altura === 350) await capturar(pagina, '2i-874x350-medida.png');
    const botoesFora = [];
    for (const nome of ['Aplicar', 'Cancelar']) {
      if (!(await inteiroNaJanela(painel.getByRole('button', { name: nome, exact: true })))) botoesFora.push(nome);
    }
    confere(botoesFora.length === 0, `${rotulo} "Aplicar" e "Cancelar" inteiros na janela (fora: ${JSON.stringify(botoesFora)})`);
  }, { width: largura, height: altura });
}

// Etapa 2i (contrato 2i): a faixa da folha fica por cima do painel "Corrigir medida" quando o painel está à esquerda
// (cota da metade direita). Medida digitada e Salvar: o aviso aparece, e um toque em 5 pontos do texto acha o aviso
// (a faixa recebe toque só durante esta conferência; o estilo volta logo depois).
for (const { largura, altura } of [{ largura: 874, altura: 402 }, { largura: 667, altura: 375 }]) {
  const rotulo = `(aviso acima do painel ${largura} x ${altura})`;
  await bloco(`celular: aviso acima do painel ${largura} x ${altura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Aviso-celular');
    await ligarDedoPeloMais(pagina);
    await tracar(pagina, RETANGULO, { tipo: 'touch' });
    await ajustar(pagina);
    await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
    await ferramenta(pagina, 'Parede').click();
    await tocarNaCota(pagina, await cotaNoLado(pagina, 'dir'));
    await digitarNoTeclado(pagina, '3250');
    await botaoDoCabecalho(pagina, /^Salvar/).click();
    await pagina.waitForTimeout(300);
    confere(
      (await painelDeMedida(pagina).count()) === 1 && (await pagina.locator('.painel-croqui.painel-esquerda').count()) === 1,
      `${rotulo} com a cota da metade direita, o painel "Corrigir medida" fica à esquerda`,
    );
    confere(await avisoVisivel(pagina, AVISO_ANTES_DE_SALVAR), `${rotulo} o aviso "Confirme ou cancele a medida antes de salvar." aparece`);
    if (largura === 874) await capturar(pagina, '2i-874x402-aviso.png');

    const aviso = pagina.locator('.faixa-folha', { hasText: AVISO_ANTES_DE_SALVAR }).first();
    const [caixaDoAviso, caixaDoPainel] = [await aviso.boundingBox(), await painelDeMedida(pagina).boundingBox()];
    confere(
      caixaDoAviso.x >= caixaDoPainel.x + caixaDoPainel.width && caixaDoAviso.x + caixaDoAviso.width <= largura,
      `${rotulo} o aviso fica ao lado do painel, sem tapar as teclas, e dentro da janela (${JSON.stringify({ caixaDoAviso, caixaDoPainel })})`,
    );
    const pontos = await aviso.evaluate((el) => {
      el.style.pointerEvents = 'auto';
      const r = el.getBoundingClientRect();
      const y = r.top + r.height / 2;
      const medidos = [0.1, 0.3, 0.5, 0.7, 0.9].map((f) => {
        const x = r.left + r.width * f;
        const alvo = document.elementFromPoint(x, y);
        return { ok: Boolean(alvo) && (alvo === el || el.contains(alvo)), alvo: alvo ? alvo.tagName + '.' + String(alvo.className?.baseVal ?? alvo.className ?? '') : 'nada' };
      });
      el.style.pointerEvents = '';
      return medidos;
    });
    const cobertos = pontos.filter((p) => !p.ok).map((p) => p.alvo);
    confere(cobertos.length === 0, `${rotulo} o texto do aviso aparece por cima do painel nos 5 pontos (cobertos por: ${JSON.stringify(cobertos)})`);
  }, { width: largura, height: altura });
}

// Etapa 2i (contrato 2i): 874 x 350 (com as barras do Safari), Parede ligada e o dedo desligado: sem rolar a página, a
// coluna de ferramentas inteira na janela, e "Dedo desligado. Ligar" inteiro e tocável. Captura: 2i-874x350-parede.png.
await bloco('celular: parede e dedo desligado 874 x 350', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Parede-celular');
  await abrirMais(pagina);
  const dedo = pagina.locator('section[aria-label="Mais"]').getByRole('button', { name: 'Desenhar com o dedo', exact: true });
  if ((await dedo.getAttribute('aria-pressed')) !== 'false') await dedo.click();
  confere((await dedo.getAttribute('aria-pressed')) === 'false', '(parede 874 x 350) o dedo fica desligado');
  await fecharMais(pagina);
  await ferramenta(pagina, 'Parede').click();
  await pagina.waitForTimeout(300);
  const itens = [['Dedo desligado. Ligar', pagina.locator('button', { hasText: 'Dedo desligado. Ligar' }).first()]];
  for (const nome of FERRAMENTAS_DE_BAIXO) itens.push([nome, ferramenta(pagina, nome)]);
  const foraDaJanela = [];
  for (const [nome, localizador] of itens) {
    if (!(await inteiroNaJanela(localizador))) foraDaJanela.push(nome);
  }
  confere(foraDaJanela.length === 0, `(parede 874 x 350) a coluna de ferramentas e "Dedo desligado. Ligar" inteiros na janela (fora: ${JSON.stringify(foraDaJanela)})`);
  const cobertos = await naoTocaveis(itens);
  confere(cobertos.length === 0, `(parede 874 x 350) um toque chega em cada item da coluna (não chegam: ${JSON.stringify(cobertos)})`);
  const semRolagem = await pagina.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1);
  confere(semRolagem, '(parede 874 x 350) a página não rola na vertical');
  await capturar(pagina, '2i-874x350-parede.png');
}, { width: 874, height: 350 });

// Lista de comandos do celular: cada um alcançável por toque; no "Mais", Exportar e Renomear com o miolo rolado.
for (const { largura, altura } of [{ largura: 402, altura: 874 }, { largura: 874, altura: 402 }]) {
  const rotulo = `(lista de comandos ${largura} x ${altura})`;
  await bloco(`celular: lista de comandos ${largura} x ${altura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Lista-celular');
    await ligarDedoPeloMais(pagina);
    await tracar(pagina, RETANGULO, { tipo: 'touch' });
    await ajustar(pagina);
    await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
    await ferramenta(pagina, 'Parede').click();

    // Com o "Mais" fechado: o cabeçalho, as ferramentas, o "Mais", e Espessura e Altura (com Parede).
    const fechado = [
      ...itensDoCabecalho(pagina),
      ['Parede', ferramenta(pagina, 'Parede')],
      ['Porta', ferramenta(pagina, 'Porta')],
      ['Janela', ferramenta(pagina, 'Janela')],
      ['Vão', ferramenta(pagina, 'Vão')],
      ['Apagar', ferramenta(pagina, 'Apagar')],
      ['Mais', pagina.getByRole('button', { name: 'Mais', exact: true })],
      ['Espessura', pagina.locator('.opcoes-da-ferramenta').getByRole('button', { name: /^Espessura/ })],
      ['Altura', pagina.locator('.opcoes-da-ferramenta').getByRole('button', { name: /^Altura/ })],
    ];
    const foraFechado = await naoTocaveis(fechado);
    confere(foraFechado.length === 0, `${rotulo} com o Mais fechado, cada comando chega por toque (não chegam: ${JSON.stringify(foraFechado)})`);

    // Com o "Mais" aberto: Ajustar, Desenhar com o dedo e Como desenhar no topo; Exportar e Renomear com o miolo rolado.
    await abrirMais(pagina);
    const mais = pagina.locator('section[aria-label="Mais"]');
    const noTopo = await naoTocaveis([
      ['Ajustar', mais.getByRole('button', { name: 'Ajustar', exact: true })],
      ['Desenhar com o dedo', mais.getByRole('button', { name: 'Desenhar com o dedo', exact: true })],
      ['Como desenhar', mais.getByRole('button', { name: 'Como desenhar', exact: true })],
    ]);
    confere(noTopo.length === 0, `${rotulo} no Mais, Ajustar, Desenhar com o dedo e Como desenhar chegam por toque (não chegam: ${JSON.stringify(noTopo)})`);
    const embaixo = [];
    for (const nome of ['Exportar', 'Renomear']) {
      if (!(await rolarEChegar(mais.getByRole('button', { name: nome, exact: true })))) embaixo.push(nome);
    }
    confere(embaixo.length === 0, `${rotulo} no Mais com o miolo rolado, Exportar e Renomear chegam por toque (não chegam: ${JSON.stringify(embaixo)})`);
  }, { width: largura, height: altura });
}

// A classe `celular` do <body> segue a tela e o toque (ver `celular.rs`): até 600 px de largura, ou até 500 px de altura com toque.
async function temClasseCelular(pagina) {
  return pagina.evaluate(() => document.body.classList.contains('celular'));
}

// Um bloco com as opções do contexto trocadas (sem toque, por exemplo). Trata erro como `bloco`.
async function blocoComOpcoes(nome, opcoes, corpo) {
  if (pulaBloco(nome)) return;
  const contexto = await navegador.newContext({ ...OPCOES_IPAD, ...opcoes });
  await contexto.addInitScript(GANCHO);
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

// Quem é celular: 1000 x 450 sem toque não é; com toque é; 960 x 600 com toque não é; 600 x 960 com toque é.
const QUEM_E_CELULAR = [
  { nome: 'sem toque 1000 x 450', largura: 1000, altura: 450, toque: false, esperado: false },
  { nome: 'com toque 1000 x 450', largura: 1000, altura: 450, toque: true, esperado: true },
  { nome: 'com toque 960 x 600', largura: 960, altura: 600, toque: true, esperado: false },
  { nome: 'com toque 600 x 960', largura: 600, altura: 960, toque: true, esperado: true },
];
for (const caso of QUEM_E_CELULAR) {
  const corpo = async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    const tem = await temClasseCelular(pagina);
    confere(tem === caso.esperado, `(quem é celular) ${caso.nome}: o body ${caso.esperado ? 'tem' : 'não tem'} a classe celular (tem: ${tem})`);
  };
  const viewport = { width: caso.largura, height: caso.altura };
  if (caso.toque) await bloco(`celular: quem é celular ${caso.nome}`, corpo, viewport);
  else await blocoComOpcoes(`celular: quem é celular ${caso.nome}`, { viewport, hasTouch: false, isMobile: false }, corpo);
}

// Medida digitada segura a saída do croqui (contrato 4c): um campo com 3250 na cota de 4000 mm. Cada saída recusa:
// o 3250 fica, a aba Croqui segue, e a frase "Confirme ou cancele a medida primeiro." aparece e toca.
// Celular (402 x 874 e 874 x 402): Planta, 3D, a seta, "Mais", o nome e o "×" do projeto da frente (com a lista aberta)
// e o "Abrir…" da lista (recusa, e a lista fecha para a frase aparecer). Tablet (1180 x 820): Planta, 3D, "Projetos", o
// nome e o "×" do projeto da frente, "Abrir…" e outro projeto: outro projeto recusa; o "×" de OUTRO projeto fecha, e a
// frente continua segurada.
const FRASE_SEGURA = 'Confirme ou cancele a medida primeiro.';
async function cotaCom3250(pagina, celular, direita = false) {
  if (celular) await ligarDedoPeloMais(pagina);
  await tracar(pagina, RETANGULO, { tipo: celular ? 'touch' : 'pen' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Parede').click();
  // Com `direita`, a cota de 4000 mm mais à direita (o painel dela abre à esquerda da folha, deixando a barra de baixo).
  const cota = direita
    ? (await cotasNaFolha(pagina)).filter((c) => Math.abs(c.v - 4000) <= 60).reduce((a, b) => (b.x > a.x ? b : a))
    : await cotaComValorAprox(pagina, 4000);
  await tocarNaCota(pagina, cota);
  await digitarNoTeclado(pagina, '3250');
}
// A frase toca? `.faixas-folha` tem `pointer-events: none`, então só nesta conferência ela e a `.faixa-folha` viram
// `auto`; o elemento que está no centro da frase tem de ser ela (ou um filho dela). Os estilos voltam logo depois.
async function fraseTocavel(pagina, frase = FRASE_SEGURA) {
  return pagina.evaluate((texto) => {
    const alvo = [...document.querySelectorAll('body *')].find(
      (el) => el.children.length === 0 && el.textContent.trim() === texto && el.getClientRects().length > 0,
    );
    if (!alvo) return false;
    const mexidos = [...document.querySelectorAll('.faixas-folha, .faixa-folha')].map((el) => [el, el.style.pointerEvents]);
    for (const [el] of mexidos) el.style.pointerEvents = 'auto';
    const r = alvo.getBoundingClientRect();
    // O centro e as duas pontas: um painel por cima do começo da frase já a deixa ilegível.
    const nos = [r.left + 4, r.left + r.width / 2, r.right - 4].map((x) => document.elementFromPoint(x, r.top + r.height / 2));
    for (const [el, antes] of mexidos) el.style.pointerEvents = antes;
    return nos.every((no) => Boolean(no) && (no === alvo || alvo.contains(no)));
  }, frase);
}
async function segurou(pagina, rotulo) {
  await pagina.waitForTimeout(400);
  const croqui = (await abaEscolhida(pagina)) === 'Croqui';
  const valor = (await textoDoPainel(pagina)).includes('3250');
  const visivel = await avisoVisivel(pagina, FRASE_SEGURA);
  const toca = await fraseTocavel(pagina);
  confere(croqui && valor && visivel && toca, `(medida digitada segura a saída) ${rotulo}: fica na Croqui, o 3250 fica, a frase aparece e toca (Croqui: ${croqui}, 3250: ${valor}, frase: ${visivel}, toca: ${toca})`);
}
async function saidasComMedidaDigitada(contexto, erros, celular, direita = false) {
  const pagina = await paginaNova(contexto, erros);
  if (!celular) {
    await novoProjeto(pagina, 'Saida-outra');
    await irParaALista(pagina);
    await esperarLista(pagina);
    await novoProjeto(pagina, 'Saida-medida');
  } else {
    await novoProjeto(pagina, 'Saida-medida');
  }
  await cotaCom3250(pagina, celular, direita);
  if (!celular) {
    await clicarAba(pagina, 'Planta');
    await segurou(pagina, 'Planta');
    await clicarAba(pagina, '3D');
    await segurou(pagina, '3D');
  }
  if (celular) {
    // Em pé, o painel cobre a barra de baixo (o "Mais"); deitado, com a cota da direita, cobre as abas. O toque é
    // conferido no que fica à vista em cada um; o clique vai direto ao botão, para testar o que ele faz nos dois.
    const abaDe = (nome) => pagina.locator('nav.abas').getByRole('tab', { name: nome, exact: true });
    for (const [nome, localizador] of [['Planta', abaDe('Planta')], ['3D', abaDe('3D')]]) {
      if (!direita) confere(await tocavel(localizador), `(medida digitada segura a saída) em pé, ${nome} chega por toque com o painel aberto`);
      await localizador.evaluate((el) => el.click());
      await segurou(pagina, nome);
    }
    await pagina.locator('header.barra-celular .projetos-lista').click();
    await segurou(pagina, 'seta (lista)');
    await pagina.locator('header.barra-celular .nome-do-projeto').click();
    await pagina.getByRole('button', { name: 'Fechar Saida-medida' }).click();
    await segurou(pagina, '× do projeto da frente (com a lista)');
    await pagina.locator('header.barra-celular .nome-do-projeto').click();
    const mais = pagina.getByRole('button', { name: 'Mais', exact: true });
    if (direita) confere(await tocavel(mais), '(medida digitada segura a saída) deitado, Mais chega por toque com o painel aberto');
    await mais.evaluate((el) => el.click());
    await segurou(pagina, 'Mais');
  } else {
    await pagina.locator('header.barra-celular .projetos-lista').click();
    await segurou(pagina, 'Projetos');
    await abrirListaDeAbertos(pagina);
    await pagina.getByRole('button', { name: 'Fechar Saida-medida' }).click();
    await segurou(pagina, '× do projeto da frente');
    await abrirListaDeAbertos(pagina);
    await pagina.locator('section.lista-de-abertos .projeto-aberto-nome', { hasText: 'Saida-outra' }).click();
    await segurou(pagina, 'outro projeto');
    await abrirListaDeAbertos(pagina);
    const abriu = await pagina.locator('section.lista-de-abertos label.botao input.escolher').evaluate((el) => {
      const ev = new MouseEvent('click', { bubbles: true, cancelable: true });
      el.dispatchEvent(ev);
      return ev.defaultPrevented;
    });
    confere(abriu === true, `(medida digitada segura a saída) "Abrir…" com medida digitada cancela o clique (defaultPrevented: ${abriu})`);
    await abrirListaDeAbertos(pagina);
    await pagina.getByRole('button', { name: 'Fechar Saida-outra' }).click();
    await pagina.waitForTimeout(300);
    // O toque no "×" fecha a lista: ela é aberta de novo, senão a conta de zero não provaria nada.
    await abrirListaDeAbertos(pagina);
    confere((await pagina.locator('section.lista-de-abertos .projeto-aberto-nome', { hasText: 'Saida-medida' }).count()) === 1, '(medida digitada segura a saída) o projeto da frente continua na lista');
    confere((await pagina.locator('section.lista-de-abertos .projeto-aberto-nome', { hasText: 'Saida-outra' }).count()) === 0, '(medida digitada segura a saída) o "×" de outro projeto fecha, sem medida no projeto da frente');
    await segurou(pagina, '× de outro projeto (a frente continua segurada)');
    if (await pagina.locator('section.lista-de-abertos').isVisible().catch(() => false)) await pagina.locator('header.barra-celular .nome-do-projeto').click();
    await pagina.locator('header.barra-celular .botao-mais').click();
    await segurou(pagina, 'Mais');
    if (await pagina.locator('section[aria-label="Mais"]').isVisible().catch(() => false)) await fecharMais(pagina);
    // O Salvar recusa com a sua própria frase ("antes de salvar"), não a da saída: confere essa frase, que aparece e toca.
    await pagina.locator('header.barra-celular .botao-salvar').click();
    await pagina.waitForTimeout(400);
    const FRASE_DO_SALVAR = 'Confirme ou cancele a medida antes de salvar.';
    confere((await abaEscolhida(pagina)) === 'Croqui', '(medida digitada segura a saída) Salvar: fica na Croqui');
    confere((await textoDoPainel(pagina)).includes('3250'), '(medida digitada segura a saída) Salvar: o 3250 continua no painel');
    confere(await avisoVisivel(pagina, FRASE_DO_SALVAR), '(medida digitada segura a saída) Salvar: a frase "antes de salvar" aparece');
    confere(await fraseTocavel(pagina, FRASE_DO_SALVAR), '(medida digitada segura a saída) Salvar: a frase "antes de salvar" toca');
  }
  if (!celular) {
    // Trocar de ferramenta continua descartando o número (só a saída do croqui segura).
    await ferramenta(pagina, 'Porta').click();
    confere((await painelDeMedida(pagina).count()) === 0, '(medida digitada segura a saída) trocar de ferramenta descarta, como antes');
    await ferramenta(pagina, 'Parede').click();
    await cotaCom3250(pagina, celular, direita);
  }
  await painelDeMedida(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
  await clicarAba(pagina, 'Planta');
  confere((await abaEscolhida(pagina)) === 'Planta', '(medida digitada segura a saída) depois de Cancelar, a Planta abre');
}
await bloco('medida digitada segura a saída do croqui (1180x820)', (c, e) => saidasComMedidaDigitada(c, e, false), { width: 1180, height: 820 });
await bloco('medida digitada segura a saída do croqui (402x874)', (c, e) => saidasComMedidaDigitada(c, e, true), { width: 402, height: 874 });
await bloco('medida digitada segura a saída do croqui (874x402, painel à esquerda; cota da direita)', (c, e) => saidasComMedidaDigitada(c, e, true, true), { width: 874, height: 402 });

// medida digitada, outras saídas: (contrato 4c, correção 1): as saídas com medida digitada que faltavam.
await bloco('medida digitada, outras saídas: o nome do próprio projeto da frente (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saida-nome');
  await cotaCom3250(pagina, false);
  await abrirListaDeAbertos(pagina);
  await pagina.locator('section.lista-de-abertos .projeto-aberto.atual .projeto-aberto-nome').click();
  await segurou(pagina, 'nome do projeto da frente');
  await painelDeMedida(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
  await clicarAba(pagina, 'Planta');
  confere((await abaEscolhida(pagina)) === 'Planta', 'medida digitada, outras saídas: nome da frente: depois de Cancelar, a Planta abre');
}, { width: 1180, height: 820 });

// Em pé, com a cota embaixo à direita, o painel abre no alto à esquerda, na altura dos avisos: a frase fica por cima dele.
for (const [largura, altura] of [[820, 1180], [744, 1133]]) {
  await bloco(`medida digitada, outras saídas: iPad em pé, painel no alto à esquerda (${largura}x${altura})`, async (contexto, erros) => {
    const rotulo = `medida digitada, outras saídas: ${largura}x${altura}`;
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Saida-em-pe');
    await tracar(pagina, RETANGULO);
    await ajustar(pagina);
    const meio = await meioDaFolha(pagina);
    await enviar(pagina, arrastePx(5, 'touch', meio, [meio[0], meio[1] + 260]));
    await enviar(pagina, [{ t: 'pointerup', id: 5, tipo: 'touch', x: meio[0], y: meio[1] + 260 }]);
    const cota = (await cotasNaFolha(pagina)).reduce((a, b) => (b.x > a.x ? b : a));
    await tocarNaCota(pagina, cota);
    await digitarNoTeclado(pagina, '3250');
    confere((await pagina.locator('.painel-croqui.painel-esquerda.painel-em-cima').count()) === 1, `${rotulo}: o painel abre no alto à esquerda`);
    await clicarAba(pagina, 'Planta');
    await segurou(pagina, `Planta (${largura}x${altura})`);
    await pagina.locator('header.barra-celular .botao-salvar').click();
    await pagina.waitForTimeout(400);
    confere(await fraseTocavel(pagina, 'Confirme ou cancele a medida antes de salvar.'), `${rotulo}: a frase do Salvar aparece inteira, por cima do painel`);
  }, { width: largura, height: altura });
}

// O aviso da página (só leitura) não fica embaixo do "Guardado só aqui", e as abas não o cobrem.
for (const [largura, altura] of [[820, 1180], [744, 1133], [1180, 820], [960, 700]]) {
  await bloco(`iPad: o aviso de só leitura aparece inteiro (${largura}x${altura})`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Aviso');
    await pagina.getByRole('button', { name: /^Salvar/ }).click();
    await esperarRodape(pagina, 'Guardado só aqui');
    const outra = await contexto.newPage();
    ligarErros(outra, erros);
    await outra.goto(base, { waitUntil: 'load' });
    await esperarLista(outra);
    await outra.getByRole('button', { name: 'Abrir', exact: true }).first().click();
    await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
    await clicarAba(outra, 'Croqui');
    await outra.waitForSelector('svg.folha');
    const cruzam = await outra.evaluate(() => {
      const caixa = (seletor) => [...document.querySelectorAll(seletor)].filter((el) => el.getClientRects().length > 0).map((el) => [seletor, el.getBoundingClientRect()]);
      const todas = ['p.aviso', '.rodape', '.abas', '.folha-caixa', '.barra-do-lado'].flatMap(caixa);
      const pares = [];
      for (const [i, [a, ra]] of todas.entries()) {
        for (const [b, rb] of todas.slice(i + 1)) {
          if (ra.left < rb.right - 1 && rb.left < ra.right - 1 && ra.top < rb.bottom - 1 && rb.top < ra.bottom - 1) pares.push(`${a} x ${b}`);
        }
      }
      return { pares, avisos: todas.filter(([nome]) => nome === 'p.aviso').length, rodapes: todas.filter(([nome]) => nome === '.rodape').length };
    });
    confere(cruzam.avisos === 1 && cruzam.rodapes === 1 && cruzam.pares.length === 0, `iPad: ${largura}x${altura}: aviso, rodapé, abas, folha e barra não se cobrem (${JSON.stringify(cruzam)})`);
    await capturar(outra, `aviso-${largura}.png`);
    await outra.close();
  }, { width: largura, height: altura });
}

// Com a lista dos abertos na tela, o primeiro toque no desenho só a fecha: com "Apagar" ligado, não apaga a parede.
await bloco('iPad: tocar no desenho com a lista aberta só fecha a lista (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Lista-apagar');
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await ferramenta(pagina, 'Apagar').click();
  const [x, y] = naTela(await camera(pagina), 2000, 800);
  const pergunta = pagina.locator('section[aria-label="Confirmar apagar"]');
  // O toque vai no elemento que está mesmo naquele ponto (não direto na folha), como no aparelho.
  const tocarNoPonto = async () => {
    await pagina.evaluate(([px, py]) => {
      const alvo = document.elementFromPoint(px, py);
      for (const tipo of ['pointerdown', 'pointerup']) {
        alvo.dispatchEvent(new PointerEvent(tipo, { pointerId: 9, pointerType: 'pen', isPrimary: true, clientX: px, clientY: py, buttons: tipo === 'pointerdown' ? 1 : 0, bubbles: true, cancelable: true }));
      }
    }, [x, y]);
    await pagina.waitForTimeout(500);
  };
  await abrirListaDeAbertos(pagina);
  await tocarNoPonto();
  confere(!(await pagina.locator('section.lista-de-abertos').isVisible()), 'iPad: o toque no desenho fecha a lista');
  confere((await pergunta.count()) === 0, 'iPad: o toque que fecha a lista não chega ao "Apagar"');
  await tocarNoPonto();
  confere((await pergunta.count()) === 1, 'iPad: o toque seguinte, no mesmo ponto, chega (a parede do cômodo pergunta antes de sair)');
}, { width: 1180, height: 820 });

for (const [largura, altura, direita] of [[402, 874, false], [874, 402, true]]) {
  const rotulo = `${largura}x${altura}`;
  await bloco(`medida digitada, outras saídas: "Abrir…" da lista cancela o clique e a lista fecha (${rotulo})`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Saida-abrir');
    await cotaCom3250(pagina, true, direita);
    await pagina.locator('header.barra-celular .nome-do-projeto').click();
    await pagina.waitForSelector('section.lista-de-abertos', { state: 'visible', timeout: 20_000 });
    const cancelado = await pagina.locator('section.lista-de-abertos label.botao input.escolher').evaluate((el) => {
      const ev = new MouseEvent('click', { bubbles: true, cancelable: true });
      el.dispatchEvent(ev);
      return ev.defaultPrevented;
    });
    confere(cancelado === true, `medida digitada, outras saídas: ${rotulo}: o "Abrir…" da lista cancela o clique (defaultPrevented: ${cancelado})`);
    await pagina.waitForTimeout(300);
    confere((await pagina.locator('section.lista-de-abertos').count()) === 0, `medida digitada, outras saídas: ${rotulo}: a lista fecha quando o "Abrir…" é recusado`);
    await segurou(pagina, '"Abrir…" da lista');
    await pagina.locator('header.barra-celular .nome-do-projeto').click();
    await pagina.locator('section.lista-de-abertos .projeto-aberto.atual .projeto-aberto-nome').click();
    await segurou(pagina, `o nome do projeto da frente, na lista (${rotulo})`);
    await painelDeMedida(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
    await clicarAba(pagina, 'Planta');
    confere((await abaEscolhida(pagina)) === 'Planta', `medida digitada, outras saídas: ${rotulo}: depois de Cancelar, a Planta abre`);
  }, { width: largura, height: altura });
}

await bloco('medida digitada, outras saídas: "Salvar e fechar" da pergunta com o 3250 na tela (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saida-salvar');
  await tracar(pagina, RETANGULO, { tipo: 'pen' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Parede').click();
  await abrirListaDeAbertos(pagina);
  await pagina.getByRole('button', { name: 'Fechar Saida-salvar', exact: true }).click();
  await pagina.waitForTimeout(400);
  confere((await pagina.locator('.confirmar-fechar').count()) === 1, 'medida digitada, outras saídas: alteração não salva: o "×" sem número abre a pergunta de fechar');
  // Com a pergunta na tela, a cota de 4000 é tocada se o toque chegar; se a pergunta a cobrir, o bloco cai aqui.
  await tocarNaCota(pagina, await cotaComValorAprox(pagina, 4000));
  await digitarNoTeclado(pagina, '3250');
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Salvar e fechar', exact: true }).click();
  await pagina.waitForTimeout(400);
  confere((await pagina.locator('.confirmar-fechar').count()) === 1, 'medida digitada, outras saídas: "Salvar e fechar" com 3250: a pergunta continua na tela');
  await segurou(pagina, '"Salvar e fechar" da pergunta');
  await pagina.locator('.confirmar-fechar button', { hasText: /^Cancelar$/ }).click();
}, { width: 1180, height: 820 });

await bloco('medida digitada, outras saídas: a Planta recusa com o painel aberto e número, e abre direto sem número (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saida-vazio');
  await tracar(pagina, RETANGULO, { tipo: 'pen' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Parede').click();
  await tocarNaCota(pagina, await cotaComValorAprox(pagina, 4000));
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  confere((await painelDeMedida(pagina).count()) === 1, 'medida digitada, outras saídas: sem número, o painel de medida abre');
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(400);
  confere((await abaEscolhida(pagina)) === 'Planta', 'medida digitada, outras saídas: painel de medida aberto SEM número digitado: a Planta abre direto');
}, { width: 1180, height: 820 });

await bloco('medida digitada, outras saídas: medida digitada e apagada com ⌫: a saída ainda recusa (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saida-apagar');
  await tracar(pagina, RETANGULO, { tipo: 'pen' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await ferramenta(pagina, 'Parede').click();
  await tocarNaCota(pagina, await cotaComValorAprox(pagina, 4000));
  await digitarNoTeclado(pagina, '3250');
  const apagar = pagina.getByRole('group', { name: 'Teclado da medida' }).getByRole('button', { name: 'Apagar dígito', exact: true });
  for (let i = 0; i < 4; i++) await apagar.click();
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(400);
  const aba = await abaEscolhida(pagina);
  const frase = await avisoVisivel(pagina, FRASE_SEGURA);
  // Apagar tudo ainda é uma edição não confirmada (o valor de antes saiu do campo): a saída recusa.
  confere(aba === 'Croqui' && frase, `medida digitada, outras saídas: apagado com ⌫, o campo mexido ainda segura a saída (aba: ${aba}, frase: ${frase})`);
}, { width: 1180, height: 820 });

await bloco('medida digitada, outras saídas: pergunta "Aplicar assim mesmo" na tela: a Planta recusa e a pergunta fica (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', OBRA_BYTES)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') }).getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  const [valor] = await valoresDasCotas(pagina);
  await abrirCota(pagina, valor);
  const atual = Number(valor.replace(/\s.*$/, '').replace(',', '.'));
  await digitarNoTeclado(pagina, String(atual + 200));
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForSelector('.painel-pergunta', { timeout: 5_000 }).catch(() => {});
  const pergunta = (await pagina.locator('.painel-pergunta').count()) > 0;
  confere(pergunta, `medida digitada, outras saídas: "Aplicar" com ${atual + 200} abre a pergunta "Aplicar assim mesmo"`);
  if (pergunta) {
    await clicarAba(pagina, 'Planta');
    await pagina.waitForTimeout(400);
    confere((await abaEscolhida(pagina)).includes('Croqui'), 'medida digitada, outras saídas: com "Aplicar assim mesmo" na tela, a Planta recusa: fica no Croqui');
    confere((await pagina.locator('.painel-pergunta').count()) > 0, 'medida digitada, outras saídas: a pergunta "Aplicar assim mesmo" continua na tela');
    confere(await avisoVisivel(pagina, FRASE_SEGURA), 'medida digitada, outras saídas: com "Aplicar assim mesmo" na tela, a frase da recusa aparece');
  }
}, { width: 1180, height: 820 });

await bloco('medida digitada, outras saídas: o "Abrir" do aviso de importação recusa (1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saida-aviso');
  await cotaCom3250(pagina, false);
  await abrirListaDeAbertos(pagina);
  await pagina.setInputFiles('input[type=file]', [
    arquivo('sala.axarq', EXEMPLO_BYTES),
    arquivo('ruim.axarq', Buffer.from('isto nao e um projeto do Axiordos Arq')),
  ]);
  const abrir = pagina.getByRole('button', { name: 'Abrir', exact: true });
  await abrir.waitFor({ timeout: 60_000 });
  await abrir.click();
  await pagina.waitForTimeout(400);
  await segurou(pagina, '"Abrir" do aviso de importação');
}, { width: 1180, height: 820 });

// iPad: a tela nova do croqui (contrato 4a-B): cabeçalho, abas, barra do lado e barra do pé, a folha, o "Mais", a
// medida, o zoom e a lista dos abertos, em cinco tamanhos. Roda também no `/tmp/dist-4a-q` (CSS estragado): tem de falhar lá.
const TELAS_DO_IPAD = [
  [1180, 820],
  [1024, 768],
  [1180, 746],
  [820, 1180],
  [744, 1133],
];

async function conferirBotoesDaTelaNova(pagina, rotulo) {
  const alvos = await pagina.evaluate(() => {
    const sel = 'header.barra-celular button, nav.abas [role=tab], .barra-do-lado button, .barra-do-pe button';
    return [...document.querySelectorAll(sel)].map((el) => {
      const r = el.getBoundingClientRect();
      const no = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return {
        nome: (el.getAttribute('aria-label') ?? el.textContent ?? '').trim(),
        w: r.width,
        h: r.height,
        visivel: r.width > 0 && r.height > 0,
        dentro: r.left >= 0 && r.top >= 0 && r.right <= window.innerWidth && r.bottom <= window.innerHeight,
        toca: Boolean(no) && (no === el || el.contains(no)),
      };
    });
  });
  const vistos = alvos.filter((a) => a.visivel);
  confere(vistos.length >= 12, `${rotulo}: o cabeçalho, as abas e as barras têm botões à vista (${vistos.length})`);
  const pequenos = vistos.filter((a) => a.w < 44 || a.h < 44).map((a) => a.nome);
  confere(pequenos.length === 0, `${rotulo}: todo botão tem 44 px ou mais (menores: ${JSON.stringify(pequenos)})`);
  const foraDaJanela = vistos.filter((a) => !a.dentro).map((a) => a.nome);
  confere(foraDaJanela.length === 0, `${rotulo}: todo botão está dentro da janela (fora: ${JSON.stringify(foraDaJanela)})`);
  const cobertos = vistos.filter((a) => !a.toca).map((a) => a.nome);
  confere(cobertos.length === 0, `${rotulo}: o centro de todo botão é ele mesmo na tela (cobertos: ${JSON.stringify(cobertos)})`);
}

async function alturaDaFolha(pagina) {
  return Math.round((await pagina.locator('svg.folha').boundingBox()).height);
}

for (const [largura, altura] of TELAS_DO_IPAD) {
  const rotulo = `${largura}x${altura}`;
  await bloco(`iPad: a tela nova do croqui ${rotulo}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Tela-nova');
    await salaComDivisoria(pagina, { divisoria: false });
    await tracar(pagina, ARCO_PORTA_DENTRO());
    const aberturas = await exportarProjeto(pagina);
    confere(contarAberturas(aberturas) === 1, `${rotulo}: a sala tem uma porta desenhada (${contarAberturas(aberturas)} aberturas, ${contarParedes(aberturas)} paredes)`);
    await ajustar(pagina);

    const corpo = await pagina.evaluate(() => ({
      nova: document.body.classList.contains('nova'),
      tablet: document.body.classList.contains('tablet'),
      vertical: document.documentElement.scrollHeight <= window.innerHeight,
      lateral: document.documentElement.scrollWidth <= window.innerWidth,
    }));
    confere(corpo.nova && corpo.tablet, `${rotulo}: o body tem "nova" e "tablet"`);
    confere(corpo.vertical && corpo.lateral, `${rotulo}: a página não rola (vertical ${corpo.vertical}, lateral ${corpo.lateral})`);
    await conferirBotoesDaTelaNova(pagina, rotulo);

    // Com cada ferramenta ligada por vez (Selecionar inclusive), o texto de cada botão da barra do lado cabe (6b).
    for (const nome of FERRAMENTAS_DE_BAIXO) {
      await ferramenta(pagina, nome).click();
      const naoCabem = await pagina.$$eval('.ferramentas-do-lado button', (els) =>
        els.filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.getAttribute('aria-label') ?? e.textContent.trim()),
      );
      confere(naoCabem.length === 0, `${rotulo} com ${nome} ligada, o texto de cada botão da barra do lado cabe (não cabem: ${JSON.stringify(naoCabem)})`);
    }
    await ferramenta(pagina, 'Parede').click();

    const geo = await pagina.evaluate(() => {
      const f = document.querySelector('svg.folha').getBoundingClientRect();
      const l = document.querySelector('.barra-do-lado').getBoundingClientRect();
      const p = document.querySelector('.barra-do-pe').getBoundingClientRect();
      return { esquerda: f.left, baixo: f.bottom, ladoDireita: l.right, peTopo: p.top };
    });
    confere(geo.esquerda >= geo.ladoDireita, `${rotulo}: a folha não encosta na barra do lado (folha em ${geo.esquerda.toFixed(0)}, barra até ${geo.ladoDireita.toFixed(0)})`);
    confere(geo.baixo <= geo.peTopo, `${rotulo}: a folha não encosta na barra do pé (folha até ${geo.baixo.toFixed(0)}, pé em ${geo.peTopo.toFixed(0)})`);

    await ferramenta(pagina, 'Parede').click();
    const alturaParede = await alturaDaFolha(pagina);
    await ferramenta(pagina, 'Porta').click();
    const alturaPorta = await alturaDaFolha(pagina);
    confere(alturaParede === alturaPorta, `${rotulo}: trocar de Parede para Porta não muda a altura da folha (${alturaParede} e ${alturaPorta})`);
    await ferramenta(pagina, 'Parede').click();

    // Uma medida: o painel inteiro na janela, as teclas com 44 px ou mais, e a folha não muda ao abrir.
    const folhaAntes = await pagina.locator('svg.folha').boundingBox();
    const [valor] = await valoresDasCotas(pagina);
    await abrirCota(pagina, valor);
    const painel = pagina.locator('section[aria-label="Corrigir medida"]');
    await painel.waitFor({ state: 'visible', timeout: 10_000 });
    const caixaPainel = await painel.boundingBox();
    const janela = pagina.viewportSize();
    confere(caixaPainel.x >= 0 && caixaPainel.y >= 0 && caixaPainel.x + caixaPainel.width <= janela.width && caixaPainel.y + caixaPainel.height <= janela.height, `${rotulo}: o painel de medida está inteiro na janela`);
    const teclas = await painel.getByRole('group', { name: 'Teclado da medida' }).getByRole('button').evaluateAll((els) =>
      els.map((e) => e.getBoundingClientRect().width >= 44 && e.getBoundingClientRect().height >= 44),
    );
    confere(teclas.length === 13 && teclas.every(Boolean), `${rotulo}: as 13 teclas têm 44 px ou mais (${teclas.length} teclas)`);
    const miolo = await painel.evaluate((el) => {
      const m = el.querySelector('.painel-miolo') ?? el;
      return m.scrollHeight <= m.clientHeight + 1;
    });
    confere(miolo, `${rotulo}: o miolo do painel não rola`);
    const folhaDepois = await pagina.locator('svg.folha').boundingBox();
    confere(Math.round(folhaDepois.width) === Math.round(folhaAntes.width) && Math.round(folhaDepois.height) === Math.round(folhaAntes.height), `${rotulo}: a folha não muda de tamanho ao abrir a medida`);
    if (largura > altura) {
      confere(caixaPainel.x >= folhaDepois.x + folhaDepois.width, `${rotulo} (deitado): o painel fica à direita da folha (painel em ${Math.round(caixaPainel.x)}, folha até ${Math.round(folhaDepois.x + folhaDepois.width)})`);
    }
    await digitarNoTeclado(pagina, '3250');
    for (const nome of ['Aproximar', 'Afastar']) {
      await pagina.getByRole('button', { name: nome, exact: true }).click();
      confere((await painel.count()) === 1 && (await painel.innerText()).includes('3250'), `${rotulo}: "${nome}" com a medida aberta mantém o painel e o 3250`);
    }
    await pagina.keyboard.press('Escape');
    confere((await painel.count()) === 0, `${rotulo}: Esc fecha a medida`);

    // Zoom: "Aproximar" multiplica por 1,25; o ponto do mundo no centro da folha não anda; "Afastar" volta.
    const c0 = await camera(pagina);
    await pagina.getByRole('button', { name: 'Aproximar', exact: true }).click();
    const c1 = await camera(pagina);
    confere(Math.abs(c1.a / c0.a - 1.25) <= 0.001, `${rotulo}: "Aproximar" multiplica a escala por 1,25 (${(c1.a / c0.a).toFixed(4)})`);
    const cx = c0.esquerda + c0.largura / 2;
    const cy = c0.topo + c0.altura / 2;
    const wx = (cx - c0.esquerda - c0.e) / c0.a;
    const wy = -(cy - c0.topo - c0.f) / c0.d;
    const [sx, sy] = naTela(c1, wx, wy);
    confere(Math.abs(sx - cx) <= 0.5 && Math.abs(sy - cy) <= 0.5, `${rotulo}: o ponto do centro da folha não anda com o zoom (${(sx - cx).toFixed(2)}, ${(sy - cy).toFixed(2)} px)`);
    await pagina.getByRole('button', { name: 'Afastar', exact: true }).click();
    const c2 = await camera(pagina);
    confere(Math.abs(c2.a / c0.a - 1) <= 0.001, `${rotulo}: "Afastar" volta à escala de antes (${(c2.a / c0.a).toFixed(4)})`);

    // "Mais": abre sem "Ajustar" e "Desenhar com o dedo"; tocar de novo fecha; Esc fecha.
    const mais = pagina.locator('header.barra-celular .botao-mais');
    await mais.click();
    await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
    confere((await mais.getAttribute('aria-expanded')) === 'true', `${rotulo}: "Mais" abre (aria-expanded true)`);
    const nomesDoMais = await pagina.locator('section[aria-label="Mais"]').getByRole('button').evaluateAll((els) =>
      els.map((e) => (e.getAttribute('aria-label') ?? e.textContent ?? '').trim()),
    );
    confere(nomesDoMais.includes('Como desenhar') && nomesDoMais.includes('Exportar') && !nomesDoMais.includes('Ajustar') && !nomesDoMais.includes('Desenhar com o dedo'), `${rotulo}: o "Mais" tem "Como desenhar" e "Exportar", sem "Ajustar" nem "Desenhar com o dedo" (${JSON.stringify(nomesDoMais)})`);
    await mais.click();
    await pagina.waitForTimeout(300);
    confere((await mais.getAttribute('aria-expanded')) === 'false', `${rotulo}: tocar de novo no "Mais" fecha (aria-expanded false)`);
    await mais.click();
    await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
    await pagina.keyboard.press('Escape');
    confere(await pagina.locator('section[aria-label="Mais"]').waitFor({ state: 'detached', timeout: 5_000 }).then(() => true, () => false), `${rotulo}: Esc fecha o "Mais"`);

    // Lista dos abertos: abre pelo nome, e um toque na "Porta" a fecha e escolhe a ferramenta.
    await abrirListaDeAbertos(pagina);
    confere(await pagina.locator('section.lista-de-abertos').isVisible(), `${rotulo}: a lista dos abertos abre pelo nome`);
    await ferramenta(pagina, 'Porta').click();
    confere(await pagina.locator('section.lista-de-abertos').waitFor({ state: 'hidden', timeout: 5_000 }).then(() => true, () => false), `${rotulo}: um toque na "Porta" fecha a lista`);
    confere((await ferramenta(pagina, 'Porta').getAttribute('aria-checked')) === 'true', `${rotulo}: a "Porta" fica escolhida`);
    await ferramenta(pagina, 'Parede').click();

    if (rotulo !== '1180x820') return;
    // Só no iPad de 1180 x 820: a Planta fica com a tela de antes, a volta ao croqui repõe a nova com a mesma câmera, e
    // reabrir o projeto salvo enquadra o mesmo que o "Ajustar" (a folha tem de estar medida antes do enquadramento).
    const temNova = () => pagina.evaluate(() => document.body.classList.contains('nova'));
    const antesDaPlanta = await camera(pagina);
    await clicarAba(pagina, 'Planta');
    await pagina.waitForSelector('svg.folha', { state: 'detached', timeout: 10_000 });
    // Antes: "a Planta tira a classe nova do body". Agora a Planta mantém "nova" e "tablet"; o zoom fica embaixo do
    // desenho, e o `.acoes-projeto` (Exportar, nome) fica escondido, porque esses botões estão no "Mais".
    const naPlanta = await pagina.evaluate(() => ({ nova: document.body.classList.contains('nova'), tablet: document.body.classList.contains('tablet') }));
    confere(naPlanta.nova && naPlanta.tablet, `${rotulo}: a Planta mantém as classes "nova" e "tablet" no body (${JSON.stringify(naPlanta)})`);
    const zoom = pagina.locator('.zoom-do-pe');
    confere((await zoom.count()) > 0 && (await zoom.first().isVisible()), `${rotulo}: na Planta, o ".zoom-do-pe" está visível`);
    const acoes = pagina.locator('.acoes-projeto');
    confere((await acoes.count()) > 0 && !(await acoes.first().isVisible()), `${rotulo}: na Planta, o ".acoes-projeto" está invisível`);
    await clicarAba(pagina, 'Croqui');
    await pagina.waitForSelector('svg.folha');
    await pagina.waitForTimeout(300);
    confere(await temNova(), `${rotulo}: voltar ao croqui repõe a classe "nova"`);
    const depoisDaPlanta = await camera(pagina);
    confere(['a', 'e', 'f'].every((k) => Math.abs(depoisDaPlanta[k] - antesDaPlanta[k]) <= 0.001), `${rotulo}: a câmera é a mesma depois da ida à Planta`);

    await pagina.getByRole('button', { name: /^Salvar/ }).click();
    await esperarRodape(pagina, 'Guardado só aqui');
    await pagina.reload({ waitUntil: 'load' });
    await esperarLista(pagina);
    await pagina.getByRole('button', { name: 'Abrir', exact: true }).first().click();
    await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
    await clicarAba(pagina, 'Croqui');
    await pagina.waitForSelector('svg.folha');
    await pagina.waitForTimeout(500);
    const reaberto = await camera(pagina);
    await ajustar(pagina);
    await pagina.waitForTimeout(300);
    const ajustado = await camera(pagina);
    confere(Math.abs(reaberto.a / ajustado.a - 1) <= 0.01, `${rotulo}: reabrir enquadra como o "Ajustar" (escala ${reaberto.a.toFixed(4)} e ${ajustado.a.toFixed(4)})`);
    confere(Math.abs(reaberto.e - ajustado.e) <= 0.01 * ajustado.largura && Math.abs(reaberto.f - ajustado.f) <= 0.01 * ajustado.altura, `${rotulo}: reabrir centra como o "Ajustar" (${(reaberto.e - ajustado.e).toFixed(1)}, ${(reaberto.f - ajustado.f).toFixed(1)} px)`);
  }, { width: largura, height: altura });
}

await navegador.close();
servidor.close();

confere(blocosRodados > 0, `${blocosRodados} de ${blocosVistos} blocos rodaram`);
confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nteste do croqui no iPad: tudo certo');
