// Teste de navegador da disposição nova do iPad (contrato 5b-B2): a Planta com o palco na tela, o zoom da Planta, o
// "Mais" do cabeçalho (nome, Exportar, resumo, Fechar), o zoom do 3D, a lista dos projetos e a recuperação.
// Serve o dist do trunk, abre a página em 1180 x 820, 820 x 1180 e 1024 x 690 (com toque) e confere:
//   Planta: o palco ocupa 95% da largura e 45% da altura; a página não rola; "Exportar", "Renomear" e o resumo da
//     página estão escondidos; a frase "Arraste para mover. Dois dedos ampliam." e "Planta: <nível>" aparecem; cada
//     botão do cabeçalho, aba e zoom tem 44 x 44 px e o toque no centro acha o próprio botão;
//   zoom da Planta: "Afastar" desligado no começo; "Aproximar" dá scale(1.25) com o centro parado; "Aproximar" até
//     desligar, em 8; "Ajustar" volta a scale(1);
//   "Mais" da Planta e do 3D: abre pelo botão, não cobre nenhuma aba, cabe na janela; renomear para "Nome novo" mantém
//     o painel aberto e o resumo dele mostra "Nome novo"; nome vazio mostra "Dê um nome ao projeto."; Exportar baixa um
//     .axarq; fecha por "Fechar", por Esc, pelo próprio botão e ao trocar de aba; ir à lista e voltar mostra o painel
//     fechado; em 402 x 874 o painel nunca aparece na Planta;
//   renomear na Planta e voltar ao croqui: nenhuma faixa "Projeto renomeado";
//   3D: a frase "Um dedo gira. Dois dedos ampliam e deslocam." e o zoom ("Aproximar" 31 vezes desliga o botão e
//     "Ajustar" o religa);
//   lista: o conteúdo tem até 884 px e fica no centro; "Novo projeto" à direita do texto e na mesma faixa de altura;
//     "Apagar" vermelho, sem fundo e a 14 px ou mais do "Exportar"; o rodapé no centro, embaixo; "Apagar" pede
//     confirmação e "Cancelar" volta;
//   recuperação: o "Guardado só aqui" não cobre o título nem o texto da recuperação.
//   avisos: o de conversão do exemplo aparece só no "Mais" (o de perda de dados à vista na página está no opfs.mjs);
//     no 3D, a falha de salvar aparece na página; com o aviso forte na tela, o "Mais" aberto não cobre os botões dele.
//
// Uso (depois de `trunk build --release` em crates/web):
//   cd /home/user/moveis-cad/crates/web && AXIORDOS_DIST=/tmp/dist-5b AXIORDOS_CAPTURAS=/tmp/cap-X NODE_PATH=/opt/node-tools/node_modules node testes/ipad.mjs
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta das capturas; padrão /tmp).
// Sai com código 1 se algo falhar, com erro no console ou com exceção na página.

import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import { extname, join, normalize, dirname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const EXEMPLO = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v22.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';

const TAMANHOS = [[1180, 820], [820, 1180], [1024, 690]];

const TIPOS = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.webmanifest': 'application/manifest+json',
  '.png': 'image/png', '.svg': 'image/svg+xml',
};

const ARGS_WEBGPU = ['--enable-unsafe-webgpu', '--enable-features=Vulkan,SkipGpuWatchdog', '--use-vulkan=swiftshader', '--disable-vulkan-surface', '--use-angle=vulkan'];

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

const EXEMPLO_BYTES = await readFile(EXEMPLO);
const arquivo = (nome, bytes) => ({ name: nome, mimeType: 'application/octet-stream', buffer: bytes });
const arred = (n) => (n == null ? '-' : Math.round(n * 10) / 10);

// Guarda o worker do armazenamento para o teste pedir uma falha.
const WORKER_GUARDADO = `(() => {
  const Original = window.Worker;
  window.Worker = function (...args) {
    const worker = new Original(...args);
    (window.__workers ??= []).push(worker);
    return worker;
  };
})();`;

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });

// Um contexto por bloco: cada um começa com o armazenamento vazio.
async function bloco(nome, largura, altura, corpo) {
  const contexto = await navegador.newContext({
    viewport: { width: largura, height: altura },
    deviceScaleFactor: 2, isMobile: true, hasTouch: true, acceptDownloads: true,
  });
  await contexto.addInitScript(WORKER_GUARDADO);
  const erros = [];
  try {
    await corpo(contexto, erros, largura, altura);
  } catch (erro) {
    confere(false, `${nome}: exceção: ${erro.message.split('\n')[0]}`);
  } finally {
    confere(erros.length === 0, `${nome}: sem erro no console (${erros.length ? erros.slice(0, 3).join(' | ') : 'nenhum'})`);
    await contexto.close();
  }
}

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
  return pagina;
}

// Importa e abre o exemplo (o projeto se chama "exemplo-v22"). Um projeto existente abre na Planta.
async function abrirExemplo(pagina) {
  await pagina.setInputFiles('input[type=file]', [arquivo('exemplo-v22.axarq', EXEMPLO_BYTES)]);
  const linha = pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("exemplo-v22")') });
  await linha.waitFor({ timeout: 60_000 });
  await linha.getByRole('button', { name: 'Abrir', exact: true }).click();
  await pagina.waitForSelector('main.corpo > .resumo', { state: 'attached', timeout: 60_000 });
}

async function irParaLista(pagina) {
  const voltar = pagina.locator('nav.projetos-abertos button.projetos-lista, header.barra-celular button.projetos-lista');
  if (await voltar.isVisible().catch(() => false)) await voltar.click();
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
}

async function abrirDaLista(pagina, { recuperar = false } = {}) {
  await irParaLista(pagina);
  const linha = pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("exemplo-v22")') });
  await linha.getByRole('button', { name: /^(Abrir|Ir para o projeto)$/ }).click();
  await pagina.waitForSelector(recuperar ? 'section.recuperacao' : 'main.corpo > .resumo', { state: 'attached', timeout: 60_000 });
}
const aba = (pagina, nome) => pagina.getByRole('tab', { name: nome, exact: true });

// O "Mais" da Planta e do 3D (no tablet). O painel fica de fora da página do celular: lá não existe.
const painelMais = (pagina) => pagina.locator('section.mais-do-projeto');

async function abrirMais(pagina) {
  await pagina.locator('header.barra-celular button.botao-mais').click();
  await painelMais(pagina).waitFor({ timeout: 20_000 });
}

async function fecharMais(pagina) {
  const painel = painelMais(pagina);
  if ((await painel.count()) === 0) return;
  await painel.getByRole('button', { name: 'Fechar', exact: true }).click();
  await painel.waitFor({ state: 'detached', timeout: 20_000 });
}

async function resumoDoMais(pagina) {
  return pagina.$$eval('section.mais-do-projeto .resumo .linha', (els) =>
    Object.fromEntries(els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? ''])),
  );
}

// Caixa de um elemento em px da janela.
async function caixa(localizador) {
  return localizador.evaluate((el) => {
    const b = el.getBoundingClientRect();
    return { esq: b.left, dir: b.right, topo: b.top, base: b.bottom, larg: b.width, alt: b.height };
  });
}

// Um texto de folha visível (o último elemento que o tem, sem filhos), para a frase e o "Planta: <nível>".
async function textoVisivel(pagina, regex) {
  return pagina.evaluate((fonte) => {
    const re = new RegExp(fonte);
    return [...document.querySelectorAll('body *')].some(
      (el) => el.children.length === 0 && re.test((el.textContent ?? '').trim()) && el.getClientRects().length > 0,
    );
  }, regex.source);
}

// O toque no centro do elemento acha o próprio elemento (ou um filho dele).
async function tocoAcha(pagina, localizador) {
  return localizador.evaluate((el) => {
    const b = el.getBoundingClientRect();
    const alvo = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
    return !!alvo && (el === alvo || el.contains(alvo));
  });
}

// --- Planta -------------------------------------------------------------------------------------------------
async function blocoPlanta(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, 'Planta').click();
  await pagina.waitForSelector('.palco', { timeout: 60_000 });
  await pagina.waitForTimeout(500);
  const rotulo = `${largura} x ${altura} Planta`;
  await pagina.screenshot({ path: join(CAPTURAS, `ipad-planta-${largura}x${altura}.png`) });

  const palco = await caixa(pagina.locator('.palco'));
  confere(palco.larg >= 0.95 * largura, `${rotulo}: o palco ocupa 95% da largura (${arred(palco.larg)} de ${largura})`);
  confere(palco.alt >= 0.45 * altura, `${rotulo}: o palco ocupa 45% da altura (${arred(palco.alt)} de ${altura})`);

  const rolagem = await pagina.evaluate(() => document.scrollingElement.scrollHeight - window.innerHeight);
  confere(rolagem <= 0, `${rotulo}: a página não rola (${arred(rolagem)} px a mais)`);

  const escondidos = await pagina.evaluate(() => {
    const visivel = (sel) => {
      const el = document.querySelector(sel);
      return !!el && el.getClientRects().length > 0;
    };
    return {
      acoes: visivel('.acoes-projeto'),
      renomear: visivel('.renomear'),
      resumo: visivel('main.corpo > .resumo'),
    };
  });
  confere(!escondidos.acoes && !escondidos.renomear && !escondidos.resumo, `${rotulo}: "Exportar", "Renomear" e o resumo da página invisíveis`);

  confere(await textoVisivel(pagina, /^Arraste para mover\. Dois dedos ampliam\.$/), `${rotulo}: a frase "Arraste para mover. Dois dedos ampliam."`);
  confere(await textoVisivel(pagina, /^Planta: /), `${rotulo}: "Planta: <nível>" visível`);

  const botoes = await pagina.locator('header.barra button, [role="tab"], .zoom-do-pe button').evaluateAll((els) =>
    els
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
  const pequenos = botoes.filter((b) => b.larg < 44 || b.alt < 44).map((b) => `${b.rotulo} ${arred(b.larg)} x ${arred(b.alt)}`);
  confere(botoes.length > 0 && pequenos.length === 0, `${rotulo}: botões do cabeçalho, abas e zoom com 44 x 44 px (${pequenos.length ? 'pequenos: ' + pequenos.join(', ') : botoes.length + ' botões'})`);
  const semToque = botoes.filter((b) => !b.proprio).map((b) => b.rotulo);
  confere(semToque.length === 0, `${rotulo}: o toque no centro de cada botão acha o próprio (${semToque.length ? 'não acha: ' + semToque.join(', ') : 'todos acham'})`);
}

// Zoom da Planta: "Afastar" desligado no começo; "Aproximar" dá 1,25 com o centro parado; até 8; "Ajustar" volta.
async function blocoZoomDaPlanta(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, 'Planta').click();
  await pagina.waitForSelector('.lamina', { timeout: 60_000 });
  const rotulo = `${largura} x ${altura} zoom da Planta`;
  const afastar = pagina.getByRole('button', { name: 'Afastar', exact: true });
  const aproximar = pagina.getByRole('button', { name: 'Aproximar', exact: true });
  const ajustar = pagina.getByRole('button', { name: 'Ajustar', exact: true });
  const lamina = pagina.locator('.lamina').first();
  const transformar = () => lamina.evaluate((el) => el.style.transform);

  confere(await afastar.isDisabled(), `${rotulo}: "Afastar" desligado no começo`);
  const palcoLarg = (await caixa(pagina.locator('.palco'))).larg;
  await aproximar.click();
  await pagina.waitForFunction(() => document.querySelector('.lamina')?.style.transform.includes('scale(1.25)'), null, { timeout: 20_000 });
  const t = await transformar();
  console.log(`  transform após "Aproximar": ${t}`);
  const x = Number((t.match(/translate\(\s*(-?[\d.]+)px/) ?? [])[1]);
  confere(Number.isFinite(x) && Math.abs(x - -palcoLarg * 0.125) <= 0.5, `${rotulo}: "Aproximar" mantém o centro parado (translate x ${x}, esperado ${arred(-palcoLarg * 0.125)})`);

  let vezes = 0;
  while (!(await aproximar.isDisabled()) && vezes < 20) {
    await aproximar.click();
    vezes++;
    await pagina.waitForTimeout(120);
  }
  const fim = await transformar();
  confere(await aproximar.isDisabled() && /scale\(8(\.0+)?\)/.test(fim), `${rotulo}: "Aproximar" desliga em 8 (${vezes} toques, ${fim})`);

  await ajustar.click();
  await pagina.waitForFunction(() => /scale\(1\)/.test(document.querySelector('.lamina')?.style.transform ?? ''), null, { timeout: 20_000 });
  confere(/scale\(1\)/.test(await transformar()), `${rotulo}: "Ajustar" volta a scale(1)`);
}

// "Mais" da Planta e do 3D (no tablet): abre, não cobre as abas, cabe na janela, renomeia, exporta e fecha.
async function blocoMais(contexto, erros, largura, altura, nomeDaAba) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, nomeDaAba).click();
  await pagina.waitForSelector('header.barra-celular button.botao-mais', { timeout: 60_000 });
  const rotulo = `${largura} x ${altura} Mais (${nomeDaAba})`;
  const botao = pagina.locator('header.barra-celular button.botao-mais');

  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 20_000 });
  confere((await botao.getAttribute('aria-expanded')) === 'true', `${rotulo}: abre pelo botão (aria-expanded true)`);

  const painel = await caixa(painelMais(pagina));
  const cabe = painel.esq >= -0.5 && painel.topo >= -0.5 && painel.dir <= largura + 0.5 && painel.base <= altura + 0.5;
  confere(cabe, `${rotulo}: o painel cabe na janela (${arred(painel.esq)}, ${arred(painel.topo)} até ${arred(painel.dir)}, ${arred(painel.base)})`);

  for (const nome of ['Croqui', 'Planta', '3D']) {
    const alvo = await aba(pagina, nome).boundingBox();
    const dentro = await pagina.evaluate(
      ({ x, y, nome }) => {
        const el = document.elementFromPoint(x, y);
        const t = [...document.querySelectorAll('[role="tab"]')].find((e) => e.textContent.trim().includes(nome));
        return !!el && !!t && t.contains(el);
      },
      { x: alvo.x + alvo.width / 2, y: alvo.y + alvo.height / 2, nome },
    );
    confere(dentro, `${rotulo}: o toque no centro de "${nome}" acha a própria aba (o painel não a cobre)`);
  }

  // Renomear mantém o painel aberto, e o resumo dele mostra o nome novo.
  await painelMais(pagina).locator('label.rotulo-campo input.campo').fill('Nome novo');
  await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.waitForSelector('footer.rodape:has-text("Guardado só aqui")', { timeout: 20_000 });
  confere((await painelMais(pagina).count()) === 1, `${rotulo}: renomear mantém o painel aberto`);
  const resumo = await resumoDoMais(pagina);
  confere(resumo['Projeto'] === 'Nome novo', `${rotulo}: o resumo do painel mostra "Nome novo" (${resumo['Projeto']})`);

  // Nome vazio: pede o nome.
  await painelMais(pagina).locator('label.rotulo-campo input.campo').fill('');
  await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.waitForFunction(() => document.body.innerText.includes('Dê um nome ao projeto.'), null, { timeout: 20_000 });
  confere(true, `${rotulo}: nome vazio mostra "Dê um nome ao projeto."`);

  // Exportar baixa um .axarq.
  const [baixado] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 20_000 }),
    painelMais(pagina).getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  confere(baixado.suggestedFilename().endsWith('.axarq'), `${rotulo}: Exportar baixa um .axarq (${baixado.suggestedFilename()})`);

  // Fecha por "Fechar", por Esc, pelo botão e ao trocar de aba.
  await fecharMais(pagina);
  confere((await painelMais(pagina).count()) === 0, `${rotulo}: fecha por "Fechar"`);
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 20_000 });
  await pagina.keyboard.press('Escape');
  await painelMais(pagina).waitFor({ state: 'detached', timeout: 20_000 });
  confere(true, `${rotulo}: fecha com Esc`);
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 20_000 });
  await botao.click();
  await painelMais(pagina).waitFor({ state: 'detached', timeout: 20_000 });
  confere(true, `${rotulo}: fecha pelo próprio botão`);
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 20_000 });
  await aba(pagina, 'Croqui').click();
  await pagina.waitForTimeout(400);
  confere((await painelMais(pagina).count()) === 0, `${rotulo}: fecha ao trocar de aba`);

  // Ir à lista e voltar: o painel volta fechado.
  await aba(pagina, nomeDaAba).click();
  await botao.click();
  await painelMais(pagina).waitFor({ timeout: 20_000 });
  await irParaLista(pagina);
  await abrirDaLista(pagina);
  await aba(pagina, nomeDaAba).click();
  await pagina.waitForSelector('header.barra-celular button.botao-mais', { timeout: 60_000 });
  confere((await painelMais(pagina).count()) === 0, `${rotulo}: ir à lista e voltar mostra o painel fechado`);
}

// Em 402 x 874 o painel nunca aparece na Planta (o "Mais" é o da barra de baixo).
async function blocoCelularSemPainel(contexto, erros) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, 'Planta').click();
  await pagina.waitForSelector('.palco', { timeout: 60_000 });
  await pagina.waitForTimeout(400);
  confere((await painelMais(pagina).count()) === 0, '402 x 874 Planta: o painel "Mais" do tablet não aparece');
}

// Renomear na Planta e voltar ao croqui: nenhuma faixa com "Projeto renomeado".
async function blocoRenomeadoNoCroqui(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, 'Planta').click();
  await abrirMais(pagina);
  await painelMais(pagina).locator('label.rotulo-campo input.campo').fill('Nome novo');
  await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.waitForSelector('footer.rodape:has-text("Guardado só aqui")', { timeout: 20_000 });
  await aba(pagina, 'Croqui').click();
  await pagina.waitForTimeout(800);
  const faixas = await pagina.locator('.faixa-folha').evaluateAll((els) => els.map((el) => el.textContent ?? ''));
  confere(!faixas.some((t) => t.includes('Projeto renomeado')), `${largura} x ${altura}: voltar ao croqui depois de renomear na Planta não mostra "Projeto renomeado" (${faixas.length} faixas)`);
}

// --- 3D -------------------------------------------------------------------------------------------------------
async function blocoTresD(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, '3D').click();
  await pagina.waitForSelector('canvas.tela3d', { timeout: 60_000 });
  await pagina.waitForTimeout(500);
  const rotulo = `${largura} x ${altura} 3D`;
  confere(await textoVisivel(pagina, /^Um dedo gira\. Dois dedos ampliam e deslocam\.$/), `${rotulo}: a frase "Um dedo gira. Dois dedos ampliam e deslocam."`);
  const aproximar = pagina.getByRole('button', { name: 'Aproximar', exact: true });
  const ajustar = pagina.getByRole('button', { name: 'Ajustar', exact: true });
  for (let i = 0; i < 31; i++) await aproximar.click();
  confere(await aproximar.isDisabled(), `${rotulo}: "Aproximar" 31 vezes desliga o botão`);
  await ajustar.click();
  confere(!(await aproximar.isDisabled()), `${rotulo}: "Ajustar" religa "Aproximar"`);
}

// --- Lista ---------------------------------------------------------------------------------------------------
async function blocoLista(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('exemplo-v22.axarq', EXEMPLO_BYTES)]);
  await pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("exemplo-v22")') }).waitFor({ timeout: 60_000 });
  const rotulo = `${largura} x ${altura} lista`;

  const conteudo = await pagina.evaluate(() => {
    const secoes = [...document.querySelectorAll('main.corpo > section')].map((s) => s.getBoundingClientRect());
    const esq = Math.min(...secoes.map((b) => b.left));
    const dir = Math.max(...secoes.map((b) => b.right));
    return { larg: dir - esq, centro: (esq + dir) / 2, janela: window.innerWidth };
  });
  confere(conteudo.larg <= 886, `${rotulo}: o conteúdo tem até 884 px (${arred(conteudo.larg)} px)`);
  confere(Math.abs(conteudo.centro - conteudo.janela / 2) <= 2, `${rotulo}: o conteúdo fica no centro (centro ${arred(conteudo.centro)}, janela ${arred(conteudo.janela / 2)})`);

  const novo = pagina.getByRole('button', { name: 'Novo projeto', exact: true });
  const texto = await pagina.locator('section.inicio p').evaluate((p) => {
    const r = document.createRange();
    r.selectNodeContents(p);
    const b = r.getBoundingClientRect();
    return { dir: b.right, topo: b.top, base: b.bottom };
  });
  const nb = await caixa(novo);
  confere(nb.esq >= texto.dir - 0.5, `${rotulo}: "Novo projeto" à direita do texto (botão em ${arred(nb.esq)}, texto até ${arred(texto.dir)})`);
  confere(nb.topo < texto.base && nb.base > texto.topo, `${rotulo}: "Novo projeto" na mesma faixa de altura do texto`);

  const linha = pagina.locator('article.projeto', { has: pagina.locator('h3:text-is("exemplo-v22")') });
  const apagar = linha.getByRole('button', { name: 'Apagar', exact: true });
  const exportar = linha.getByRole('button', { name: 'Exportar', exact: true });
  const cor = await apagar.evaluate((el) => {
    const s = getComputedStyle(el);
    return { cor: s.color, fundo: s.backgroundColor };
  });
  confere(cor.cor === 'rgb(155, 44, 44)', `${rotulo}: "Apagar" na cor vermelha (${cor.cor})`);
  confere(cor.fundo === 'rgba(0, 0, 0, 0)' || cor.fundo === 'transparent', `${rotulo}: "Apagar" sem fundo (${cor.fundo})`);
  const ab = await caixa(apagar);
  const ae = await caixa(exportar);
  const folga = Math.max(ab.esq - ae.dir, ae.esq - ab.dir);
  confere(folga >= 14, `${rotulo}: "Apagar" a pelo menos 14 px do "Exportar" (${arred(folga)} px)`);

  const rodape = await caixa(pagina.locator('footer.rodape'));
  const centroRodape = (rodape.esq + rodape.dir) / 2;
  confere(Math.abs(centroRodape - largura / 2) <= 2, `${rotulo}: o rodapé no centro (${arred(centroRodape)})`);
  confere(rodape.base >= altura - 40, `${rotulo}: o rodapé embaixo (base ${arred(rodape.base)} de ${altura})`);

  await apagar.click();
  await pagina.waitForSelector('button:has-text("Cancelar")', { timeout: 20_000 });
  await pagina.getByRole('button', { name: 'Cancelar', exact: true }).click();
  confere((await linha.count()) === 1, `${rotulo}: "Apagar" pede confirmação e "Cancelar" volta (o projeto segue na lista)`);

  // Com um projeto aberto, de volta à lista: "Projetos" e o projeto na faixa.
  await abrirDaLista(pagina);
  await irParaLista(pagina);
  await pagina.waitForSelector('.projeto-aberto', { timeout: 20_000 });
  const naFaixa = await pagina.locator('nav.projetos-abertos .projeto-aberto-nome').allInnerTexts();
  confere(naFaixa.length === 1 && naFaixa[0].includes('exemplo-v22') && (await pagina.locator('nav.projetos-abertos button.projetos-lista').isVisible()), `${rotulo}: com um projeto aberto, "Projetos" e ele na faixa (${naFaixa.join(', ')})`);
}

// --- Avisos ---------------------------------------------------------------------------------------------------
async function blocoAvisos(contexto, erros, largura, altura) {
  const rotulo = `${largura} x ${altura} avisos`;
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, 'Planta').click();
  const naPagina = pagina.locator('main.corpo > .avisos');
  confere((await naPagina.textContent()).includes('convertido para a versão') && !(await naPagina.isVisible()), `${rotulo}: o aviso de conversão não ocupa a página`);
  await abrirMais(pagina);
  confere(await painelMais(pagina).getByText('convertido para a versão').isVisible(), `${rotulo}: o aviso de conversão está no "Mais"`);

  // Renomear falha com o painel aberto: o aviso forte entra em cima, e os botões dele continuam tocáveis.
  await pagina.evaluate(() => window.__workers.at(-1).postMessage({ tipo: 'teste', falharProxima: 1 }));
  await painelMais(pagina).locator('label.rotulo-campo input.campo').fill('Nome que falha');
  await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.locator('.erro-forte').waitFor({ timeout: 20_000 });
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 1, `${rotulo}: o "Mais" continua aberto junto do aviso forte`);
  const botoes = await pagina.$$eval('.erro-forte button', (els) => els.map((b) => {
    const r = b.getBoundingClientRect();
    const achado = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return [b.textContent.trim(), !!achado && b.contains(achado)];
  }));
  confere(botoes.length >= 2 && botoes.every(([, toca]) => toca), `${rotulo}: o "Mais" não cobre os botões do aviso forte (${JSON.stringify(botoes)})`);
  const painel = await caixa(painelMais(pagina));
  const forte = await caixa(pagina.locator('.erro-forte'));
  confere(painel.topo >= forte.base, `${rotulo}: o "Mais" começa abaixo do aviso forte (${arred(painel.topo)} e ${arred(forte.base)})`);
  const rodape = await caixa(pagina.locator('footer.rodape'));
  const abas = await caixa(pagina.locator('nav.abas'));
  confere(rodape.dir <= abas.esq || rodape.topo >= abas.base || rodape.base <= abas.topo, `${rotulo}: o texto comprido do rodapé não passa por baixo das abas`);
  confere(painel.topo >= 0 && painel.base <= altura + 0.5, `${rotulo}: com o aviso forte, o "Mais" cabe na janela (${arred(painel.topo)} a ${arred(painel.base)})`);
  await pagina.screenshot({ path: join(CAPTURAS, `ipad-aviso-forte-${largura}.png`) });

  // No 3D, com o aparelho parado, "Salvar" recusa e diz isso na página.
  await fecharMais(pagina);
  await aba(pagina, '3D').click();
  await pagina.locator('header.barra-celular button.botao-salvar').click();
  await naPagina.getByText('Não foi possível salvar').waitFor({ timeout: 10_000 }).catch(() => {});
  confere((await naPagina.isVisible()) && (await naPagina.textContent()).includes('Não foi possível salvar'), `${rotulo}: no 3D, a falha de salvar aparece na página`);
  await pagina.screenshot({ path: join(CAPTURAS, `ipad-aviso-3d-${largura}.png`) });
}

// --- Recuperação ----------------------------------------------------------------------------------------------
async function blocoRecuperacao(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await abrirExemplo(pagina);
  await aba(pagina, 'Planta').click();
  await abrirMais(pagina);
  await painelMais(pagina).locator('label.rotulo-campo input.campo').fill('Nome sem salvar');
  await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.waitForSelector('footer.rodape:has-text("Guardado só aqui")', { timeout: 20_000 });
  await pagina.reload({ waitUntil: 'load' });
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
  await abrirDaLista(pagina, { recuperar: true });
  const rotulo = `${largura} x ${altura} recuperação`;
  const rodape = await caixa(pagina.locator('footer.rodape'));
  const titulo = await caixa(pagina.locator('section.recuperacao h2'));
  const texto = await caixa(pagina.locator('section.recuperacao > p').first());
  const cruza = (a, b) => a.esq < b.dir && b.esq < a.dir && a.topo < b.base && b.topo < a.base;
  confere(!cruza(rodape, titulo), `${rotulo}: o "Guardado só aqui" não cobre o título`);
  confere(!cruza(rodape, texto), `${rotulo}: o "Guardado só aqui" não cobre o texto`);
}

// --- Roteiro -------------------------------------------------------------------------------------------------
for (const [largura, altura] of TAMANHOS) {
  const r = `${largura} x ${altura}`;
  await bloco(`${r} Planta`, largura, altura, (c, e) => blocoPlanta(c, e, largura, altura));
  await bloco(`${r} zoom da Planta`, largura, altura, (c, e) => blocoZoomDaPlanta(c, e, largura, altura));
  await bloco(`${r} Mais da Planta`, largura, altura, (c, e) => blocoMais(c, e, largura, altura, 'Planta'));
  await bloco(`${r} Mais do 3D`, largura, altura, (c, e) => blocoMais(c, e, largura, altura, '3D'));
  await bloco(`${r} renomeado não aparece no croqui`, largura, altura, (c, e) => blocoRenomeadoNoCroqui(c, e, largura, altura));
  await bloco(`${r} 3D`, largura, altura, (c, e) => blocoTresD(c, e, largura, altura));
  await bloco(`${r} lista`, largura, altura, (c, e) => blocoLista(c, e, largura, altura));
  await bloco(`${r} avisos`, largura, altura, (c, e) => blocoAvisos(c, e, largura, altura));
  await bloco(`${r} recuperação`, largura, altura, (c, e) => blocoRecuperacao(c, e, largura, altura));
}
await bloco('402 x 874 sem painel na Planta', 402, 874, (c, e) => blocoCelularSemPainel(c, e));

await navegador.close();
servidor.close();
if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s):`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nipad.mjs: tudo certo');
