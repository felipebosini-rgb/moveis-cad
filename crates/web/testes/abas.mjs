// Teste de navegador dos vários projetos abertos no iPad (T1, PR 1): a faixa de abas, o teto, a troca de
// aba sem perder nada, o fechar com pergunta, a outra janela e a gravação parada.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque) e confere:
//   escolher 3 arquivos de uma vez (um inválido) -> "Guardando 1 de 3…" enquanto importa; o aviso de erro
//     traz os 2 bons e o motivo do ruim; "Abrir os 2" -> 2 abas, na ordem, a primeira na frente;
//   renomear na aba 1, ir à 2, voltar: a alteração, o "•" da faixa e a vista da planta continuam; a aba 3D
//     fica marcada ao voltar, e a cena 3D é solta (a GPU é destruída) ao sair dela;
//   "Projetos" não fecha nenhuma aba;
//   fechar com pendência: Cancelar (segue aberta), Salvar e fechar (o salvo volta ao abrir), Fechar sem
//     salvar (reabrir oferece a recuperação, e "Voltar à lista" a fecha de novo);
//   com o projeto aberto, "Ir para o projeto" no lugar de "Abrir" e "Apagar" desligado com a dica;
//   abrir o que já está aberto só traz a aba para a frente; dois toques rápidos não abrem duas vezes;
//   o 6º projeto é recusado com aviso ("Feche um para abrir …");
//   outra janela vê o projeto da aba de trás como só leitura, e consegue escrever depois que ele fecha;
//   gravação parada com 2 pendentes -> um botão de exportar por projeto;
//   fechar durante a abertura (a faixa larga, Apagar recusado, reabrir na mesma abertura, a posse só
//     volta com o soltar); a abertura que não rouba a frente; a falha de abertura com o nome do projeto,
//     e a falha volta à lista (não à vizinha);
//   fechar com o aparelho ainda confirmando (atrasoMs): o × espera, e a alteração feita na espera faz a
//     pergunta voltar; "Abrir os 2" com a lista desligada enquanto abre, e o segundo toma a frente se o
//     primeiro falha; a recuperação com o aviso da importação na frente, e a falha volta à aba de onde se
//     tocou; com a gravação parada, fechar a recuperação fecha na hora;
//   salvar que falha e "Salvar e fechar" (não fecha, e exporta); a aba de trás com o botão de exportar;
//   a órbita 3D e o rascunho do nome sobrevivem a trocar de aba; importar homônimo de aberto;
//   a outra janela escreve, renomeia, salva e reabre;
//   celular (402 x 874 e 874 x 402; 375 x 667 na lista): cabeçalho grava e protege (Desfazer e Refazer só no croqui,
//     renomear pelo Mais com botão e Enter, falha ao gravar o nome); só leitura na segunda janela; recuperação e
//     gravação parada com o Mais aberto; lista dos abertos e pergunta de fechar por cima do Mais (quatro projetos);
//   sem erro no console.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/abas.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta das capturas;
// padrão /tmp). Usa o Chromium do Playwright que já está instalado (não roda `playwright install`).
//
// As falhas do worker vêm de mensagens de teste ({tipo: "teste"}) enviadas pelo objeto Worker da página
// (guardado por um gancho antes de a página carregar). A casca nunca as manda.

import { createServer } from 'node:http';
import { readFile, stat, mkdtemp } from 'node:fs/promises';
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

// As flags do WebGPU por software (as mesmas do `abrir.mjs`): sem elas a vista 3D não tem dispositivo.
const ARGS_WEBGPU = [
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,SkipGpuWatchdog',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--use-angle=vulkan',
];

// Antes de qualquer script da página: guarda cada Worker criado (o do armazenamento é o único), para o
// teste lhe mandar mensagens; e guarda os dispositivos de GPU, para ver se a cena 3D foi solta.
const GANCHO = `
  const Original = window.Worker;
  window.Worker = function (...args) {
    const worker = new Original(...args);
    (window.__workers ??= []).push(worker);
    return worker;
  };
  if (typeof GPUAdapter !== 'undefined') {
    const pedir = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = function (...a) {
      return pedir.apply(this, a).then((d) => {
        (window.__dispositivos ??= []).push(d);
        d.lost.then((info) => {
          d.__motivo = info.reason;
        });
        return d;
      });
    };
  }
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

async function novoContexto(navegador, largura = 1180, altura = 820) {
  const contexto = await navegador.newContext({ ...OPCOES_IPAD, viewport: { width: largura, height: altura } });
  await contexto.addInitScript(GANCHO);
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

async function esperarTexto(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction((t) => document.body.innerText.includes(t), texto, { timeout: limiteMs });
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

// O resumo existe na aba de planta e na de 3D, mas fica oculto na 3D: confere-se que está na página.
async function resumoDaTela(pagina) {
  await pagina.waitForSelector('main.corpo > .resumo', { state: 'attached', timeout: 30_000 });
  // Na aba 3D não há imagem da planta: só espera a imagem quando ela existe.
  await pagina.waitForFunction(() => {
    const img = document.querySelector('img.planta-img');
    return !img || img.complete;
  }, null, { timeout: 30_000 });
  const linhas = await pagina.$$eval('main.corpo > .resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  return Object.fromEntries(linhas);
}

// No celular a lista dos abertos só existe com ela aberta (o botão do nome a abre). As funções que leem a faixa
// abrem a lista antes. Sem `header.barra-celular` (a lista de projetos no tablet, que tem a faixa) não fazem nada.
async function abrirListaDeAbertos(pagina) {
  if (await pagina.locator('section.lista-de-abertos').isVisible().catch(() => false)) return;
  await pagina.locator('button.nome-do-projeto').click();
  await pagina.waitForSelector('section.lista-de-abertos', { state: 'visible', timeout: 20_000 });
}

async function abrirListaSeCelular(pagina) {
  if ((await pagina.locator('header.barra-celular').count()) > 0) await abrirListaDeAbertos(pagina);
}

// As abas da faixa, na ordem: o nome-base, se há alteração não salva, e se é a da frente.
async function abasDaFaixa(pagina) {
  // No tablet a lista fica por cima da tela: se foi aberta só para ler, fecha de novo. No celular ela empurra a página.
  const jaAberta = (await pagina.locator('section.lista-de-abertos').count()) > 0;
  await abrirListaSeCelular(pagina);
  const abas = await pagina.$$eval('.projeto-aberto', (els) =>
    els.map((el) => {
      const nome = el.querySelector('.projeto-aberto-nome');
      const rotulo = nome.getAttribute('aria-label') ?? '';
      return {
        nome: rotulo.replace(', alterações não salvas', ''),
        pendente: rotulo.includes('alterações não salvas'),
        atual: el.classList.contains('atual') && nome.getAttribute('aria-current') === 'page',
      };
    }),
  );
  // Conferir e tocar num passo só: a lista pode fechar sozinha (o projeto da frente mudou) entre um e outro.
  if (!jaAberta) await pagina.evaluate(() => document.querySelector('body.tablet section.lista-de-abertos') && document.querySelector('button.nome-do-projeto').click());
  return abas;
}

// Espera haver `n` projetos abertos. Com um projeto na frente, a lista dos abertos fecha ao trocar de projeto: por isso
// cada volta a abre de novo (`abasDaFaixa`) em vez de esperar numa lista que pode ter fechado.
async function esperarAbertos(pagina, n, limiteMs = 60_000) {
  const fim = Date.now() + limiteMs;
  while ((await abasDaFaixa(pagina)).length !== n || (await pagina.locator('.resumo').count()) === 0) {
    if (Date.now() > fim) throw new Error(`não chegou a ${n} projetos abertos`);
    await pagina.waitForTimeout(100);
  }
}

// Espera o projeto `base` sair dos abertos, olhando a lista aberta (fechada, ela não provaria nada).
async function esperarSemAba(pagina, base, limiteMs = 20_000) {
  const fim = Date.now() + limiteMs;
  while ((await abasDaFaixa(pagina)).some((aba) => aba.nome === base)) {
    if (Date.now() > fim) throw new Error(`"${base}" continua entre os abertos`);
    await pagina.waitForTimeout(100);
  }
}

async function temPendente(pagina, base) {
  return (await abasDaFaixa(pagina)).find((aba) => aba.nome === base)?.pendente ?? false;
}

// O botão de uma aba da faixa (pelo nome-base; com o "•" o rótulo muda).
function botaoDaAba(pagina, base, pendente = false) {
  const nome = pendente ? `${base}, alterações não salvas` : base;
  return pagina.getByRole('button', { name: nome, exact: true });
}

// Fecha a aba `base` pelo "×" da faixa. Só o "×" solta a posse: "Projetos" não fecha.
async function fecharAba(pagina, base) {
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: `Fechar ${base}`, exact: true }).click();
  await esperarSemAba(pagina, base);
}

async function irParaLista(pagina) {
  // No celular o botão "Projetos" fica no cabeçalho, fora da lista dos abertos.
  const voltar = pagina.locator('nav.projetos-abertos button.projetos-lista, header.barra-celular button.projetos-lista');
  if (await voltar.isVisible().catch(() => false)) await voltar.click();
  await esperarLista(pagina);
}

// A linha do projeto pelo nome-base na lista. O localizador é pelo nome, não pelo índice: a lista reordena
// quando um projeto é gravado, e um índice lido antes podia apontar para outro projeto.
async function linhaDe(pagina, base) {
  const textos = await pagina.locator('article.projeto h3').allInnerTexts();
  if (!textos.includes(base)) throw new Error(`sem a linha "${base}" (a lista tem: ${textos.join(', ')})`);
  return pagina.locator('article.projeto', { has: pagina.locator(`h3:text-is("${base}")`) });
}

// Espera a aba atual ser a do projeto `base` (a faixa marca a atual com a classe "atual" e aria-current).
async function esperarAbaAtual(pagina, base) {
  await abrirListaSeCelular(pagina);
  await pagina.waitForFunction(
    (b) => {
      const aba = document.querySelector('.projeto-aberto.atual .projeto-aberto-nome');
      return aba?.getAttribute('aria-current') === 'page' && (aba.getAttribute('aria-label') ?? '').replace(', alterações não salvas', '') === b;
    },
    base,
    { timeout: 30_000 },
  );
}

// Abre pela lista (ou traz para a frente, se já está aberto: o botão é "Ir para o projeto"). Depois do clique
// espera a aba atual ser a do projeto; `esperarAba: false` só nos casos em que a abertura é fechada no meio.
async function abrirDaLista(pagina, base, { esperarAba = true } = {}) {
  await irParaLista(pagina);
  const linha = await linhaDe(pagina, base);
  await linha.getByRole('button', { name: /^(Abrir|Ir para o projeto)$/ }).click();
  if (esperarAba) await esperarAbaAtual(pagina, base);
}

async function esperarListaCom(pagina, nomes) {
  await pagina.waitForFunction(
    (esperados) => {
      const textos = [...document.querySelectorAll('article.projeto h3')].map((h) => h.textContent);
      return esperados.every((n) => textos.includes(n));
    },
    nomes,
    { timeout: 30_000 },
  );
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

// Quantos "Renomear" o "Mais" oferece (0 se o projeto está só para leitura).
async function contarRenomear(pagina) {
  const onde = await abrirMaisDoProjeto(pagina);
  const quantos = await onde.getByRole('button', { name: 'Renomear', exact: true }).count();
  await fecharMaisDoProjeto(pagina);
  return quantos;
}

async function renomearEEsperar(pagina, nome) {
  const onde = await abrirMaisDoProjeto(pagina);
  await onde.locator('label.rotulo-campo input.campo').fill(nome);
  await onde.getByRole('button', { name: 'Renomear', exact: true }).click();
  await esperarRodape(pagina, 'Guardado só aqui');
  await fecharMaisDoProjeto(pagina);
}

// Dois dedos afastados na planta: eventos de ponteiro sintéticos no palco (o CDP não entregava o toque
// neste ambiente). Os gestos (`gesto.rs`) só leem o id, a posição e o tipo do ponteiro.
async function pinca(pagina) {
  await pagina.locator('.palco').evaluate((palco) => {
    const ev = (tipo, id, x, y) =>
      palco.dispatchEvent(
        new PointerEvent(tipo, { pointerId: id, pointerType: 'touch', isPrimary: id === 1, clientX: x, clientY: y, bubbles: true, cancelable: true }),
      );
    const r = palco.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    ev('pointerdown', 1, cx - 40, cy);
    ev('pointerdown', 2, cx + 40, cy);
    for (let i = 1; i <= 10; i++) {
      const d = 40 + i * 8;
      ev('pointermove', 1, cx - d, cy);
      ev('pointermove', 2, cx + d, cy);
    }
    ev('pointerup', 1, cx - 120, cy);
    ev('pointerup', 2, cx + 120, cy);
  });
}

// "Abrir os 2" abre um projeto depois do outro: o resumo da sala já aparece com o quarto ainda abrindo, e uma gravação que
// para nessa hora derruba a abertura dele. Espera o quarto abrir e volta para a sala.
async function esperarOsDois(pagina) {
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await esperarAbaAtual(pagina, 'quarto');
  await resumoDaTela(pagina);
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala').click();
  await esperarAbaAtual(pagina, 'sala');
  await resumoDaTela(pagina);
}

// Renomear com a gravação já parada: a alteração fica só na memória (o rodapé não volta a "Guardado").
async function renomearSemEsperar(pagina, nome) {
  const onde = await abrirMaisDoProjeto(pagina);
  await onde.locator('label.rotulo-campo input.campo').fill(nome);
  await onde.getByRole('button', { name: 'Renomear', exact: true }).click();
  await fecharMaisDoProjeto(pagina);
}

// O transform da lâmina da planta: a vista (zoom e posição) dela.
async function transformDaLamina(pagina) {
  return pagina.locator('.lamina').first().evaluate((el) => el.style.transform);
}

// Um arquivo para o `setInputFiles` (o nome, o tipo e os bytes).
function arquivo(nome, bytes) {
  return { name: nome, mimeType: 'application/octet-stream', buffer: bytes };
}

async function capturar(pagina, nome) {
  const caminho = join(CAPTURAS, nome);
  await pagina.screenshot({ path: caminho }).catch(() => {});
  console.log(`captura: ${caminho}`);
}

// A imagem do canvas da 3D guardada com um nome, e a fração de pixels que mudam entre duas delas
// (o mesmo critério de abrir.mjs).
async function guardarCaptura(pagina, nome) {
  const png = await pagina.locator('canvas.tela3d').screenshot();
  await pagina.evaluate(
    async ({ b64, nome }) => {
      const img = new Image();
      img.src = 'data:image/png;base64,' + b64;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = img.naturalWidth;
      c.height = img.naturalHeight;
      const x = c.getContext('2d');
      x.drawImage(img, 0, 0);
      (window.__capturas ??= {})[nome] = x.getImageData(0, 0, c.width, c.height).data;
    },
    { b64: png.toString('base64'), nome },
  );
}

async function diferencaEntre(pagina, a, b) {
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

const EXEMPLO_BYTES = await readFile(EXEMPLO);
const RUIM = Buffer.from('isto nao e um projeto do Axiordos Arq');

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });
const errosGerais = [];

// Um bloco por contexto: cada um começa com o OPFS vazio.
// AXIORDOS_SO: roda só os blocos cujo nome começa por ele (sem ele, todos).
const SO = process.env.AXIORDOS_SO ?? '';

async function bloco(nome, corpo, { largura = 1180, altura = 820 } = {}) {
  if (!nome.startsWith(SO)) return;
  const contexto = await novoContexto(navegador, largura, altura);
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

// 1. Escolher vários, o aviso com o ruim, "Abrir os 2", a faixa, a vista e a volta.
await bloco('varios e abas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  confere((await pagina.getAttribute('input[type=file]', 'multiple')) !== null, 'o botão aceita vários arquivos (multiple)');
  confere((await pagina.locator('label.botao').first().innerText()).includes('Abrir projetos (.axarq)'), 'o botão diz "Abrir projetos (.axarq)"');

  // Três de uma vez, um inválido no meio. Atraso no worker para ver o "Guardando 1 de 3…".
  await testeDoWorker(pagina, { atrasoMs: 400 });
  await pagina.setInputFiles('input[type=file]', [
    arquivo('sala.axarq', EXEMPLO_BYTES),
    arquivo('ruim.axarq', RUIM),
    arquivo('quarto.axarq', EXEMPLO_BYTES),
  ]);
  await esperarTexto(pagina, 'Guardando 1 de 3', 15_000);
  confere(true, 'enquanto importa: "Guardando 1 de 3…"');
  await pagina.waitForSelector('.aviso-lista[role="alert"]', { timeout: 60_000 });
  await testeDoWorker(pagina, { atrasoMs: 0 });
  const aviso = await pagina.locator('.aviso-lista[role="alert"]').innerText();
  confere(aviso.includes('2 projetos guardados neste aparelho.'), `o aviso conta os 2 bons (${aviso.split('\n')[0]})`);
  confere(/“ruim\.axarq”: .+\./.test(aviso), 'o aviso traz a linha do ruim com o motivo ("“ruim.axarq”: <motivo>.")');
  confere(
    (await pagina.locator('.aviso-lista[role="alert"]').getByRole('button', { name: 'Abrir os 2', exact: true }).count()) === 1,
    'o aviso de erro traz "Abrir os 2"',
  );
  await capturar(pagina, 'abas-varios.png');
  await esperarListaCom(pagina, ['sala', 'quarto']);
  confere(true, 'os 2 bons estão na lista (o ruim não entrou)');

  await pagina.getByRole('button', { name: 'Abrir os 2', exact: true }).click();
  await esperarAbertos(pagina, 2);
  let abas = await abasDaFaixa(pagina);
  confere(JSON.stringify(abas.map((a) => a.nome)) === '["sala","quarto"]', `"Abrir os 2": duas abas na ordem da escolha (${abas.map((a) => a.nome).join(', ')})`);
  confere(abas[0].atual && !abas[1].atual, 'a primeira aberta fica na frente');

  // Renomear na aba da frente: o "•" aparece, e a alteração fica só na aba até salvar.
  await renomearEEsperar(pagina, 'Sala Nova');
  confere(await temPendente(pagina, 'sala'), 'renomear: a faixa mostra o "•" de sala');

  // Dois dedos afastados ampliam a planta: a vista (zoom e posição) é a que a aba guarda.
  const antesDaPinca = await transformDaLamina(pagina);
  await pinca(pagina);
  const vistaDaSala = await transformDaLamina(pagina);
  confere(vistaDaSala !== antesDaPinca, 'a pinça amplia a planta de sala');

  // Ir a quarto: sala continua aberta, com a alteração.
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  abas = await abasDaFaixa(pagina);
  confere(abas.length === 2 && abas.find((a) => a.nome === 'quarto').atual, 'trocar para quarto: nada fecha, quarto na frente');
  confere(abas.find((a) => a.nome === 'sala').pendente, 'trocar para quarto: sala segue com a alteração');

  // Voltar a sala: o nome novo, o "•", e a planta na vista de antes.
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala', true).click();
  const resumoSala = await resumoDaTela(pagina);
  confere(resumoSala['Projeto'] === 'Sala Nova', `voltar a sala: a alteração continua (${resumoSala['Projeto']})`);
  confere(await temPendente(pagina, 'sala'), 'voltar a sala: o "•" continua');
  confere((await transformDaLamina(pagina)) === vistaDaSala, 'voltar a sala: a planta continua na vista de antes');

  // A vista 3D: a cena nasce na primeira ida, a aba 3D continua marcada ao voltar, e a GPU é solta ao sair.
  await pagina.getByRole('tab', { name: '3D', exact: true }).click();
  await pagina.waitForFunction(() => (window.__dispositivos ?? []).length >= 1, null, { timeout: 90_000 });
  confere(true, 'a vista 3D de sala montou a cena (dispositivo de GPU)');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  await pagina.waitForFunction(() => (window.__dispositivos ?? []).some((d) => d.__motivo === 'destroyed'), null, { timeout: 30_000 });
  confere(true, 'sair da aba 3D de sala solta a cena (a GPU é destruída)');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala', true).click();
  await resumoDaTela(pagina);
  confere(
    (await pagina.getByRole('tab', { name: '3D', exact: true }).getAttribute('aria-selected')) === 'true',
    'voltar a sala: a aba 3D continua marcada',
  );
  await pagina.getByRole('tab', { name: 'Planta', exact: true }).click();

  // "Projetos" vai à lista e não fecha nenhuma aba.
  await irParaLista(pagina);
  await esperarLista(pagina);
  abas = await abasDaFaixa(pagina);
  confere(abas.length === 2, '"Projetos" não fecha as abas (continuam 2)');
  const linhaSala = await linhaDe(pagina, 'sala');
  confere((await linhaSala.getByRole('button', { name: 'Ir para o projeto', exact: true }).count()) === 1, 'na lista, o aberto diz "Ir para o projeto"');

  // Fechar com pendência: Cancelar deixa a aba, e a pergunta diz o nome.
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar sala', exact: true }).click();
  await pagina.waitForSelector('.confirmar-fechar', { timeout: 10_000 });
  const pergunta = await pagina.locator('.confirmar-fechar p').first().innerText();
  confere(pergunta === '“sala” tem alterações não salvas.', `fechar com pendência: a pergunta na tela (${pergunta})`);
  await capturar(pagina, 'abas-confirmar.png');
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Cancelar', exact: true }).click();
  confere((await pagina.locator('.confirmar-fechar').count()) === 0, 'Cancelar: a pergunta some');
  confere((await abasDaFaixa(pagina)).some((a) => a.nome === 'sala' && a.pendente), 'Cancelar: sala segue aberta, com a alteração');

  // Salvar e fechar: a aba fecha, e o salvo volta ao abrir.
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar sala', exact: true }).click();
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Salvar e fechar', exact: true }).click();
  await esperarSemAba(pagina, 'sala', 30_000);
  confere(true, 'Salvar e fechar: a aba de sala sai');
  // A lista reordena depois da gravação: espera "sala" ser a primeira linha antes de abrir.
  await irParaLista(pagina);
  await pagina.waitForFunction(() => document.querySelector('article.projeto h3')?.textContent === 'sala', null, { timeout: 30_000 });
  await abrirDaLista(pagina, 'sala');
  const reaberta = await resumoDaTela(pagina);
  confere(reaberta['Projeto'] === 'Sala Nova', `Salvar e fechar: o salvo volta ao abrir (${reaberta['Projeto']})`);

  // Fechar sem salvar: reabrir oferece a recuperação; "Voltar à lista" fecha a aba de novo.
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Quarto Novo');
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar quarto', exact: true }).click();
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Fechar sem salvar', exact: true }).click();
  await esperarSemAba(pagina, 'quarto', 30_000);
  await abrirDaLista(pagina, 'quarto');
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `Fechar sem salvar: reabrir oferece a recuperação (${titulo})`);
  // "Voltar à lista" sempre vai à lista (S1), mesmo com a vizinha (sala) aberta: a aba sai e a lista aparece.
  await pagina.getByRole('button', { name: 'Voltar à lista', exact: true }).click();
  await esperarLista(pagina);
  const depoisDaVolta = await abasDaFaixa(pagina);
  confere(
    !depoisDaVolta.some((a) => a.nome === 'quarto') && depoisDaVolta.some((a) => a.nome === 'sala'),
    '"Voltar à lista" na recuperação fecha a aba quarto, e sala segue aberta na faixa',
  );
  confere((await pagina.locator('.resumo').count()) === 0, '"Voltar à lista" vai à lista: nenhum projeto na frente');
}, {});

// 2. Teto de quantidade, "Ir para o projeto", Apagar bloqueado, dois toques.
await bloco('teto e já aberto', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const nomes = ['um', 'dois', 'tres', 'quatro', 'cinco', 'seis'];
  await pagina.setInputFiles('input[type=file]', nomes.map((n) => arquivo(`${n}.axarq`, EXEMPLO_BYTES)));
  await pagina.waitForSelector('p[role="status"]:has-text("6 projetos guardados neste aparelho.")', { timeout: 90_000 });
  await pagina.getByRole('button', { name: 'Abrir os 6', exact: true }).click();
  await pagina.waitForSelector('p[role="alert"]:has-text("Feche um para abrir “seis”.")', { timeout: 90_000 });
  const abas = await abasDaFaixa(pagina);
  confere(abas.length === 5, `o 6º é recusado: 5 abertos (${abas.length})`);
  const aviso = await pagina.locator('p[role="alert"]').innerText();
  confere(aviso === 'Há projetos demais abertos para a memória do aparelho. Feche um para abrir “seis”.', `o 6º é recusado com aviso (${aviso})`);
  await capturar(pagina, 'abas-teto.png');
  await irParaLista(pagina);
  const linhaSeis = await linhaDe(pagina, 'seis');
  confere((await linhaSeis.getByRole('button', { name: 'Abrir', exact: true }).count()) === 1, 'o recusado segue fechado (o botão é "Abrir")');

  // Abrir o que já está aberto só traz a aba para a frente; "Apagar" fica desligado com a dica.
  const linhaUm = await linhaDe(pagina, 'um');
  await linhaUm.getByRole('button', { name: 'Ir para o projeto', exact: true }).click();
  await pagina.waitForSelector('main.corpo > .resumo', { state: 'attached', timeout: 30_000 });
  confere((await abasDaFaixa(pagina)).find((a) => a.nome === 'um').atual, 'abrir o já aberto só traz a aba para a frente');
  confere((await abasDaFaixa(pagina)).length === 5, 'abrir o já aberto não cria aba');
  await irParaLista(pagina);
  const linhaUmDeNovo = await linhaDe(pagina, 'um');
  confere(await linhaUmDeNovo.getByRole('button', { name: 'Apagar', exact: true }).isDisabled(), 'Apagar desligado com o projeto aberto');
  confere((await linhaUmDeNovo.innerText()).includes('Feche o projeto para apagar.'), 'a dica "Feche o projeto para apagar." aparece');

  // Fechar uma aba abre a vaga; dois toques rápidos em "Abrir" não abrem duas vezes.
  await fecharAba(pagina, 'cinco');
  await irParaLista(pagina);
  // Dois cliques seguidos no mesmo botão, antes de a tela trocar: só uma abertura (o segundo acha a aba).
  await pagina.evaluate(() => {
    const linha = [...document.querySelectorAll('article.projeto')].find((el) => el.querySelector('h3')?.textContent === 'seis');
    const botao = [...linha.querySelectorAll('button')].find((b) => b.textContent === 'Abrir');
    botao.click();
    botao.click();
  });
  await esperarAbertos(pagina, 5);
  await irParaLista(pagina);
  const depois = await abasDaFaixa(pagina);
  confere(depois.filter((a) => a.nome === 'seis').length === 1, `dois toques em "Abrir" não abrem duas vezes (${depois.map((a) => a.nome).join(', ')})`);
}, {});

// 3. Outra janela: a aba de trás é só leitura nela, e ela escreve depois que a aba fecha.
await bloco('outra janela', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await a.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await esperarListaCom(a, ['sala', 'quarto']);
  await abrirDaLista(a, 'sala');
  await resumoDaTela(a);
  await abrirDaLista(a, 'quarto');
  await resumoDaTela(a);
  confere((await abasDaFaixa(a)).find((x) => x.nome === 'quarto').atual, 'aba A: quarto na frente, sala ficou de trás');

  const b = await paginaNova(contexto, erros);
  await abrirDaLista(b, 'sala');
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 30_000 });
  confere((await contarRenomear(b)) === 0, 'outra janela: a aba de trás aparece só para leitura');

  // A de trás fecha na janela A (sem alteração): a frente segue com quarto.
  await fecharAba(a, 'sala');
  confere((await abasDaFaixa(a)).find((x) => x.nome === 'quarto').atual, 'fechar a de trás: a frente continua com quarto');

  // B fecha a aba só de leitura e abre de novo: agora ganha a posse de escrita.
  await fecharAba(b, 'sala');
  await abrirDaLista(b, 'sala');
  await b.waitForSelector('header.barra-celular button.botao-salvar', { timeout: 30_000 });
  confere((await contarRenomear(b)) === 1, 'depois que a de trás fecha, a outra janela escreve (Renomear)');
}, {});

// 4. Gravação parada com dois projetos pendentes: um botão de exportar por projeto.
await bloco('gravacao parada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("2 projetos guardados neste aparelho.")', { timeout: 60_000 });
  await pagina.getByRole('button', { name: 'Abrir os 2', exact: true }).click();
  await esperarAbertos(pagina, 2);
  await esperarOsDois(pagina);

  // "Abrir os 2" deixa sala na frente. A gravação para na alteração dela; depois quarto também fica só na memória.
  await testeDoWorker(pagina, { falharProxima: 1 });
  await renomearSemEsperar(pagina, 'Sala Falha');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  await renomearSemEsperar(pagina, 'Quarto Falha');
  await pagina.waitForFunction(
    () => [...document.querySelectorAll('.erro-forte button')].filter((b) => b.textContent.startsWith('Exportar “')).length === 2,
    null,
    { timeout: 20_000 },
  );
  const botoes = await pagina.locator('.erro-forte button', { hasText: 'Exportar “' }).allInnerTexts();
  confere(botoes.includes('Exportar “sala”') && botoes.includes('Exportar “quarto”'), `gravação parada: um botão de exportar por projeto (${botoes.join(' | ')})`);
  await capturar(pagina, 'abas-gravacao-parada.png');

  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar “sala”")'),
  ]);
  confere(download.suggestedFilename() === 'sala.axarq', `"Exportar “sala”" entrega o sala.axarq (${download.suggestedFilename()})`);
  const pastaTemp = await mkdtemp(join(tmpdir(), 'axiordos-abas-'));
  await download.saveAs(join(pastaTemp, 'sala.axarq'));

  // Recarregar com as duas pendências pede confirmação, e Cancelar volta.
  await pagina.locator('.erro-forte button:has-text("Recarregar")').click();
  await esperarErroForte(pagina, 'Há alterações só na memória', 5_000);
  confere(true, 'Recarregar com alterações só na memória pede confirmação');
  await pagina.locator('.erro-forte button:has-text("Cancelar")').click();
}, {});

// 5. Fechar durante a abertura: a faixa larga, Apagar recusado, reabrir na mesma abertura, e a posse só
//    volta com o soltar (a outra janela escreve depois). A posse é segurada pelo teste (atrasoPosseMs).
await bloco('fechar durante a abertura', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await a.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await esperarListaCom(a, ['sala', 'quarto']);
  await testeDoWorker(a, { atrasoPosseMs: 4000 });
  await abrirDaLista(a, 'sala', { esperarAba: false });
  confere((await abasDaFaixa(a)).some((x) => x.nome === 'sala'), 'a aba de sala aparece enquanto abre');
  await fecharAba(a, 'sala');
  confere((await abasDaFaixa(a)).length === 0, 'fechar durante a abertura: a faixa deixa a aba');
  const linha = await linhaDe(a, 'sala');
  confere(await linha.getByRole('button', { name: 'Apagar', exact: true }).isDisabled(), 'apagar recusado enquanto a posse da abertura que fechou ainda não voltou');
  confere((await linha.innerText()).includes('Feche o projeto para apagar.'), 'a dica "Feche o projeto para apagar." aparece na abertura que fechou');

  // Abrir de novo nesse intervalo: a mesma abertura continua (sem outra posse), e o projeto abre.
  await linha.getByRole('button', { name: 'Abrir', exact: true }).click();
  await a.waitForFunction(() => !!document.querySelector('.resumo'), null, { timeout: 60_000 });
  const reaberta = await resumoDaTela(a);
  confere(!!reaberta['Projeto'], `reabrir durante a abertura que fechou: o projeto abre (${reaberta['Projeto']})`);
  let abas = await abasDaFaixa(a);
  confere(abas.length === 1 && abas[0].nome === 'sala' && abas[0].atual, 'reabrir: uma aba só, sala na frente');

  // Outra janela: sala tem posse nesta aba, então lá ela é só leitura.
  const b = await paginaNova(contexto, erros);
  await abrirDaLista(b, 'sala');
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 60_000 });
  confere((await contarRenomear(b)) === 0, 'segunda janela vê sala só para leitura');
  await fecharAba(b, 'sala');

  // Fechar durante a abertura sem reabrir: a posse volta e é solta, e a base fica livre para a outra janela.
  await abrirDaLista(a, 'quarto', { esperarAba: false });
  await fecharAba(a, 'quarto');
  await a.waitForTimeout(6_000);
  await abrirDaLista(b, 'quarto');
  await b.waitForSelector('header.barra-celular button.botao-salvar', { timeout: 30_000 });
  confere((await contarRenomear(b)) === 1, 'depois de a abertura que fechou soltar a posse, a outra janela escreve em quarto');
}, {});

// 6. A abertura que não rouba a frente (o usuário trocou para a lista enquanto abria), e a falha de abertura
//    com o nome do projeto no aviso.
await bloco('abertura: frente e falhas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await testeDoWorker(pagina, { atrasoPosseMs: 3000 });
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("2 projetos guardados neste aparelho.")', { timeout: 60_000 });
  await pagina.getByRole('button', { name: 'Abrir os 2', exact: true }).click();
  await irParaLista(pagina);
  await esperarLista(pagina);
  // As duas posses (3 s cada, segurada pelo teste) terminam depois; a lista segue na frente.
  await pagina.waitForTimeout(8_000);
  const abas = await abasDaFaixa(pagina);
  confere(abas.length === 2 && !abas.some((a) => a.atual), `abertura que termina depois de ir à lista não rouba a frente (${abas.map((a) => a.nome).join(', ')})`);
  confere((await pagina.locator('.resumo').count()) === 0, 'a lista segue na frente depois das duas aberturas');

  // Falha de abertura: quarto fecha, e a próxima abertura dele falha na posse. O aviso diz o nome e o motivo.
  await testeDoWorker(pagina, { atrasoPosseMs: 0, falharPosse: 1 });
  await fecharAba(pagina, 'quarto');
  await irParaLista(pagina);
  const linhaQuarto = await linhaDe(pagina, 'quarto');
  await linhaQuarto.getByRole('button', { name: /^(Abrir|Ir para o projeto)$/ }).click();
  await pagina.waitForSelector('[role="alert"]:has-text("Não foi possível abrir “quarto”")', { timeout: 30_000 });
  confere(true, 'falha de abertura: o aviso diz "Não foi possível abrir “quarto”"');
  // A abertura tocou na lista e falhou: a lista segue na frente, não a vizinha sala (que continua aberta atrás).
  confere(
    (await pagina.locator('.resumo').count()) === 0 && (await pagina.locator('h2:has-text("Projetos neste aparelho")').count()) === 1,
    'a abertura que falha volta à lista (a lista fica na frente, a vizinha sala não)',
  );
  confere((await abasDaFaixa(pagina)).map((a) => a.nome).join(',') === 'sala', 'depois da falha, a faixa tem só sala (quarto saiu)');
}, {});

// 7. Gravação que para com alteração de duas abas: o botão de exportar da aba de trás; a pergunta de fechar
//    com a gravação parada; "Salvar e fechar" que falha não fecha e exporta.
await bloco('gravacao parada nas abas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("2 projetos guardados neste aparelho.")', { timeout: 60_000 });
  await pagina.getByRole('button', { name: 'Abrir os 2', exact: true }).click();
  await esperarAbertos(pagina, 2);
  await esperarOsDois(pagina);

  // Salvar, trocar de aba, falhar: a sala (de trás) fica só na memória, e o botão de exportar é dela.
  await renomearEEsperar(pagina, 'Sala Nova');
  await renomearEEsperar(pagina, 'Sala Dois');
  await testeDoWorker(pagina, { falharProxima: 1 });
  await pagina.getByRole('button', { name: 'Salvar alterações', exact: true }).click();
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  const botoes = await pagina.locator('.erro-forte button', { hasText: 'Exportar' }).allInnerTexts();
  confere(botoes.length === 1 && botoes[0] === 'Exportar agora', `a aba de trás (sala) ganha o botão de exportar (${botoes.join(' | ')})`);
  confere((await abasDaFaixa(pagina)).find((a) => a.nome === 'sala')?.pendente === true, 'a sala de trás segue com o "•"');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar agora")'),
  ]);
  confere(download.suggestedFilename() === 'sala.axarq', `o botão da aba de trás entrega o sala.axarq (${download.suggestedFilename()})`);

  // A pergunta de fechar com a gravação parada é a de "só na memória".
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar sala', exact: true }).click();
  await pagina.waitForSelector('.confirmar-fechar', { timeout: 10_000 });
  const pergunta = await pagina.locator('.confirmar-fechar p').first().innerText();
  confere(pergunta.includes('só estão na memória'), `fechar com a gravação parada pergunta "só na memória" (${pergunta})`);
  confere((await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Fechar e perder', exact: true }).count()) === 1, 'a pergunta oferece "Fechar e perder"');
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Cancelar', exact: true }).click();
  confere((await abasDaFaixa(pagina)).some((a) => a.nome === 'sala'), 'Cancelar: sala segue aberta');
}, {});

// 8. "Salvar e fechar" com a gravação que falha: a aba não fecha (espera o aparelho), e o aviso leva a exportar.
await bloco('salvar e fechar que falha', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("Projeto “sala” guardado neste aparelho.")', { timeout: 60_000 });
  await abrirDaLista(pagina, 'sala');
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Sala Tres');
  await testeDoWorker(pagina, { falharProxima: 1 });
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar sala', exact: true }).click();
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Salvar e fechar', exact: true }).click();
  await pagina.waitForFunction(() => document.body.innerText.includes('não foi fechado'), null, { timeout: 30_000 });
  confere((await abasDaFaixa(pagina)).some((a) => a.nome === 'sala'), 'Salvar e fechar com a falha: a aba não fecha');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar agora")'),
  ]);
  confere(download.suggestedFilename() === 'sala.axarq', `e a aba que ficou aberta exporta o sala.axarq (${download.suggestedFilename()})`);
}, {});

// 9. O rascunho do nome sobrevive a trocar de aba; a órbita 3D volta igual; importar um nome igual ao de
//    um projeto aberto guarda com outro nome.
await bloco('rascunho, órbita e homônimo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("2 projetos guardados neste aparelho.")', { timeout: 60_000 });
  await pagina.getByRole('button', { name: 'Abrir os 2', exact: true }).click();
  await esperarAbertos(pagina, 2);

  // Rascunho: escrever o nome no "Mais" sem apertar "Renomear", trocar de aba (o painel fecha) e reabrir o "Mais".
  const onde = await abrirMaisDoProjeto(pagina);
  await onde.locator('label.rotulo-campo input.campo').fill('Rascunho do nome');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala', false).click();
  await resumoDaTela(pagina);
  const reaberto = await abrirMaisDoProjeto(pagina);
  confere(
    (await reaberto.locator('label.rotulo-campo input.campo').inputValue()) === 'Rascunho do nome',
    'o rascunho do nome sobrevive a trocar de aba (conferido reabrindo o "Mais")',
  );
  await fecharMaisDoProjeto(pagina);

  // Órbita 3D: gira, sai para quarto, volta: a imagem volta igual à girada (e diferente da inicial).
  await pagina.getByRole('tab', { name: '3D', exact: true }).click();
  await pagina.waitForFunction(() => (window.__dispositivos ?? []).length >= 1, null, { timeout: 90_000 });
  await pagina.waitForTimeout(1_500);
  await guardarCaptura(pagina, 'inicio');
  const caixa = await pagina.locator('canvas.tela3d').boundingBox();
  const cx = caixa.x + caixa.width / 2;
  const cy = caixa.y + caixa.height / 2;
  await pagina.mouse.move(cx, cy);
  await pagina.mouse.down();
  await pagina.mouse.move(cx + 160, cy + 30, { steps: 12 });
  await pagina.mouse.up();
  await pagina.waitForTimeout(1_500);
  await guardarCaptura(pagina, 'girada');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto').click();
  await resumoDaTela(pagina);
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala', false).click();
  await resumoDaTela(pagina);
  await pagina.waitForTimeout(1_500);
  await guardarCaptura(pagina, 'volta');
  const girou = await diferencaEntre(pagina, 'inicio', 'girada');
  const voltou = await diferencaEntre(pagina, 'girada', 'volta');
  confere(girou > 0.02, `o gesto de órbita muda a imagem (${(girou * 100).toFixed(1)}%)`);
  confere(voltou < 0.01, `a órbita 3D volta igual ao trocar de aba (diferença ${(voltou * 100).toFixed(2)}%)`);
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala', false).click();
  await pagina.getByRole('tab', { name: 'Planta', exact: true }).click();

  // Homônimo: importar "sala" com a sala aberta guarda com outro nome, e diz isso.
  await irParaLista(pagina);
  await esperarLista(pagina);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("sala-2")', { timeout: 60_000 });
  const aviso = await pagina.locator('p[role="status"]:has-text("sala-2")').first().innerText();
  confere(aviso.includes('“sala” já estava em uso neste aparelho') || aviso.includes('já existia'), `importar homônimo de aberto: aviso diz o nome novo (${aviso})`);
  confere((await abasDaFaixa(pagina)).some((a) => a.nome === 'sala') && (await linhaDe(pagina, 'sala-2')) !== null, 'o homônimo entra como sala-2, e sala segue aberta');
}, {});

// 10. A outra janela escreve depois que a de trás fecha: renomeia, salva, fecha e o salvo volta ao abrir.
await bloco('outra janela escreve', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await a.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await esperarListaCom(a, ['sala']);
  await abrirDaLista(a, 'sala');
  await resumoDaTela(a);
  const b = await paginaNova(contexto, erros);
  await abrirDaLista(b, 'sala');
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 30_000 });
  await fecharAba(a, 'sala');
  await fecharAba(b, 'sala');
  await abrirDaLista(b, 'sala');
  await b.waitForSelector('header.barra-celular button.botao-salvar', { timeout: 30_000 });
  await renomearEEsperar(b, 'Vinda B');
  await b.getByRole('button', { name: 'Salvar alterações', exact: true }).click();
  await esperarRodape(b, 'Guardado só aqui');
  await fecharAba(b, 'sala');
  await abrirDaLista(b, 'sala');
  const reaberta = await resumoDaTela(b);
  confere(reaberta['Projeto'] === 'Vinda B', `a outra janela renomeou, salvou e reabriu com o nome novo (${reaberta['Projeto']})`);
}, {});

// 11. Fechar com o aparelho ainda confirmando (atrasoMs): o "×" espera ("Fechando…"); uma alteração feita
//     durante a espera faz a pergunta voltar, e nada se perde (o salvo e a alteração chegam ao reabrir).
await bloco('fechar esperando o aparelho', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("Projeto “sala” guardado neste aparelho.")', { timeout: 60_000 });
  await abrirDaLista(pagina, 'sala');
  await resumoDaTela(pagina);
  // Cada operação do aparelho demora 2,5 s: o salvar fica na fila, sem confirmação.
  await testeDoWorker(pagina, { atrasoMs: 2500 });
  await renomearSemEsperar(pagina, 'Sala Um');
  await pagina.getByRole('button', { name: 'Salvar alterações', exact: true }).click();
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar sala', exact: true }).click();
  await pagina.waitForFunction(() => document.querySelector('.confirmar-fechar')?.textContent.includes('Fechando “sala”'), null, { timeout: 5_000 });
  confere(true, '× com o aparelho ainda confirmando: a aba mostra "Fechando “sala”…" (espera, sem perguntar)');
  // Enquanto espera, a pessoa renomeia: a alteração nova não está salva.
  await renomearSemEsperar(pagina, 'Sala Dois');
  await pagina.waitForFunction(
    () => [...document.querySelectorAll('.confirmar-fechar p')].some((p) => p.textContent === '“sala” tem alterações não salvas.'),
    null,
    { timeout: 30_000 },
  );
  confere(true, 'a alteração feita durante a espera faz a pergunta voltar ("“sala” tem alterações não salvas.")');
  confere((await abasDaFaixa(pagina)).some((a) => a.nome === 'sala' && a.pendente), 'a aba segue aberta, com o "•"');
  confere((await resumoDaTela(pagina))['Projeto'] === 'Sala Dois', 'nada se perde: a tela segue com o nome novo');
  // Salvar e fechar: o salvo (com as duas alterações) volta ao abrir.
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Salvar e fechar', exact: true }).click();
  await esperarSemAba(pagina, 'sala', 60_000);
  await abrirDaLista(pagina, 'sala');
  confere((await resumoDaTela(pagina))['Projeto'] === 'Sala Dois', 'Salvar e fechar depois da espera: o nome novo volta ao abrir');
}, {});

// 12. "Abrir os 2" com a posse lenta: a lista fica desligada enquanto abre (Apagar e Abrir de quem está na
//     fila ficam desligados), e quando o primeiro falha, o segundo toma a frente.
await bloco('abrir os N: lista desligada e falha na frente', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("2 projetos guardados neste aparelho.")', { timeout: 60_000 });
  await testeDoWorker(pagina, { atrasoPosseMs: 4000, falharPosse: 1 });
  await pagina.getByRole('button', { name: 'Abrir os 2', exact: true }).click();
  await irParaLista(pagina);
  await esperarLista(pagina);
  const linhaQuarto = await linhaDe(pagina, 'quarto');
  confere(await linhaQuarto.getByRole('button', { name: 'Apagar', exact: true }).isDisabled(), 'Abrir os 2 em andamento: Apagar de quarto (ainda na fila) fica desligado');
  confere(await linhaQuarto.getByRole('button', { name: 'Abrir', exact: true }).isDisabled(), 'Abrir os 2 em andamento: Abrir de quarto fica desligado');

  await pagina.waitForSelector('[role="alert"]:has-text("Não foi possível abrir “sala”")', { timeout: 60_000 });
  await esperarAbertos(pagina, 1);
  const abas = await abasDaFaixa(pagina);
  confere(
    abas.length === 1 && abas[0].nome === 'quarto' && abas[0].atual,
    `"Abrir os 2" com o primeiro falhando: o segundo (quarto) toma a frente (${abas.map((a) => a.nome).join(', ')})`,
  );
  const aviso = await pagina.locator('[role="alert"]').innerText();
  confere(aviso.includes('Não foi possível abrir “sala”') && !aviso.includes('quarto'), `o aviso diz só a falha de sala (${aviso})`);
  // Terminado o laço, a lista volta a abrir: sala (que falhou) pode ser aberta de novo.
  await irParaLista(pagina);
  const linhaSala = await linhaDe(pagina, 'sala');
  confere(await linhaSala.getByRole('button', { name: 'Abrir', exact: true }).isEnabled(), 'terminado o laço, "Abrir" de sala (que falhou) volta a ficar ligado');
}, {});

// 13. Recuperação na frente: o aviso da tela (aqui, o da importação) aparece com a recuperação na frente, e a
//     abertura que falha a partir dele volta à aba de onde se tocou (quarto), não à vizinha (sala). Por fim,
//     com a gravação parada, fechar a recuperação não espera o aparelho e fecha na hora.
await bloco('recuperação com aviso e toque', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES), arquivo('quarto.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("2 projetos guardados neste aparelho.")', { timeout: 60_000 });
  // quarto com alteração não salva no diário: fechar sem salvar, e abrir de novo oferece a recuperação.
  await abrirDaLista(pagina, 'quarto');
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Quarto Novo');
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar quarto', exact: true }).click();
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Fechar sem salvar', exact: true }).click();
  await esperarSemAba(pagina, 'quarto', 30_000);
  // Ordem da faixa: quarto (recuperação), depois sala. A recuperação de quarto é a aba de onde se toca.
  await abrirDaLista(pagina, 'quarto');
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  await abrirDaLista(pagina, 'sala');
  await resumoDaTela(pagina);
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto', true).click();
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  confere(true, 'a recuperação de quarto está na frente');

  // Importa um terceiro com a recuperação na frente: o aviso da importação aparece nessa tela. O "Abrir…" fica na lista dos abertos.
  await abrirListaSeCelular(pagina);
  await pagina.setInputFiles('input[type=file]', [arquivo('extra.axarq', EXEMPLO_BYTES)]);
  await pagina.waitForSelector('p[role="status"]:has-text("Projeto “extra” guardado neste aparelho.")', { timeout: 60_000 });
  confere((await pagina.locator('section.recuperacao').count()) === 1, 'com a importação, a recuperação segue na frente');
  confere((await pagina.getByRole('button', { name: 'Abrir', exact: true }).count()) === 1, 'o aviso da importação aparece na recuperação, com o botão "Abrir"');
  await capturar(pagina, 'abas-recuperacao-aviso.png');

  // "Abrir" com a posse recusada: extra falha, e a frente volta a quarto (de onde se tocou), não a sala.
  await testeDoWorker(pagina, { falharPosse: 1 });
  await pagina.getByRole('button', { name: 'Abrir', exact: true }).click();
  await pagina.waitForSelector('[role="alert"]:has-text("Não foi possível abrir “extra”")', { timeout: 60_000 });
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  confere((await abasDaFaixa(pagina)).find((a) => a.nome === 'quarto')?.atual === true, 'a abertura que falhou volta à aba de onde se tocou (quarto), não à vizinha (sala)');

  // Gravação parada por uma alteração de sala. Com quarto na recuperação, "×" fecha na hora (não espera o aparelho).
  await testeDoWorker(pagina, { falharProxima: 1 });
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'sala').click();
  await resumoDaTela(pagina);
  await renomearSemEsperar(pagina, 'Sala Falha');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, 'quarto', true).click();
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  await abrirListaSeCelular(pagina);
  await pagina.getByRole('button', { name: 'Fechar quarto', exact: true }).click();
  await esperarSemAba(pagina, 'quarto', 5_000);
  confere((await pagina.locator('.confirmar-fechar').count()) === 0 && !(await pagina.innerText('body')).includes('não foi fechado'), 'com a gravação parada, fechar a recuperação fecha na hora (sem espera, sem erro)');
}, {});

// Medidas da faixa na tela (em px da janela): a caixa da faixa e a do "×" da aba atual, se o toque no centro
// do "×" acha o próprio botão, as linhas em que os itens da faixa estão, e a rolagem da página.
async function medidasDaBarra(pagina) {
  await abrirListaSeCelular(pagina);
  // Renomear rola a página até o campo, embaixo da planta: a barra se mede com a página no alto.
  await pagina.evaluate(() => window.scrollTo(0, 0));
  return pagina.evaluate(() => {
    const caixa = (el) => {
      if (!el) return null;
      const b = el.getBoundingClientRect();
      return { esq: b.left, dir: b.right, topo: b.top, base: b.bottom, altura: b.height };
    };
    const faixa = document.querySelector('nav.projetos-abertos');
    const fechar = document.querySelector('.projeto-aberto.atual button.projeto-aberto-fechar');
    let tocoNoFechar = false;
    if (fechar) {
      const b = fechar.getBoundingClientRect();
      const alvo = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
      tocoNoFechar = !!alvo && fechar.contains(alvo);
    }
    // Numa linha = todos os itens se cruzam na vertical (itens de alturas diferentes não têm o mesmo topo).
    const caixas = faixa ? [...faixa.children].map((el) => el.getBoundingClientRect()) : [];
    const numaLinha = caixas.length > 0 && Math.max(...caixas.map((b) => b.top)) < Math.min(...caixas.map((b) => b.bottom));
    // Só no celular (cabeçalho de 48 px e lista em coluna): os botões do cabeçalho, cada item e cada "×" da lista.
    const botoesDoCabecalho = [...document.querySelectorAll('header.barra button')]
      .map((el) => ({ el, b: el.getBoundingClientRect() }))
      .filter(({ b }) => b.width > 0 && b.height > 0)
      .map(({ el, b }) => ({
        rotulo: el.getAttribute('aria-label') ?? el.textContent.trim(),
        esq: b.left,
        dir: b.right,
        topo: b.top,
        base: b.bottom,
        larg: b.width,
        alt: b.height,
      }));
    const itens = faixa ? [...faixa.querySelectorAll('.projeto-aberto')].map((el) => caixa(el)) : [];
    const xs = faixa
      ? [...faixa.querySelectorAll('button.projeto-aberto-fechar')].map((el) => {
          const b = el.getBoundingClientRect();
          const alvo = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
          return { rotulo: el.getAttribute('aria-label') ?? '', esq: b.left, dir: b.right, tocoNoProprio: !!alvo && el.contains(alvo) };
        })
      : [];
    return {
      tela: document.documentElement.clientWidth,
      botoesDoCabecalho,
      itens,
      xs,
      navRolagem: faixa ? faixa.scrollWidth - faixa.clientWidth : 0,
      faixa: caixa(faixa),
      fechar: caixa(fechar),
      atual: caixa(document.querySelector('.projeto-aberto.atual')),
      cabecalho: caixa(document.querySelector('header.barra')),
      tocoNoFechar,
      itensNumaLinha: faixa ? numaLinha : null,
      rolagemHorizontal: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      rolagemDaJanela: window.scrollX,
    };
  });
}

const arred = (n) => (n == null ? '-' : Math.round(n * 10) / 10);

// O "×" da aba atual inteiro dentro da faixa e da tela, com o toque nele achando o botão, e a página sem
// rolagem na horizontal.
function confereBarra(m, rotulo) {
  const fechar = m.fechar;
  const faixa = m.faixa;
  const dentroDaFaixa = !!fechar && !!faixa && fechar.esq >= faixa.esq - 0.5 && fechar.dir <= faixa.dir + 0.5;
  const dentroDaTela = !!fechar && fechar.esq >= -0.5 && fechar.dir <= m.tela + 0.5;
  const medidas = `"×" de ${arred(fechar?.esq)} a ${arred(fechar?.dir)}, faixa de ${arred(faixa?.esq)} a ${arred(faixa?.dir)}, tela ${m.tela}`;
  confere(dentroDaFaixa, `${rotulo}: o "×" da aba atual inteiro dentro da faixa (${medidas})`);
  confere(dentroDaTela, `${rotulo}: o "×" da aba atual inteiro dentro da tela (${medidas})`);
  confere(m.tocoNoFechar, `${rotulo}: o toque no centro do "×" acha o próprio botão`);
  confere(m.rolagemHorizontal <= 0 && m.rolagemDaJanela === 0, `${rotulo}: a página não rola na horizontal (rolagem ${m.rolagemHorizontal}, janela ${m.rolagemDaJanela})`);
}

// No celular: os botões do cabeçalho com 44 x 44 ou mais e nenhum cobrindo outro; a altura do cabeçalho (48 px);
// um projeto por linha, sem um cobrir o outro; o "×" de todos os projetos inteiro na tela, com o toque no centro
// achando o próprio botão; a lista sem rolagem lateral.
function confereCelular(m, rotulo) {
  const alturaCab = m.cabecalho?.altura ?? 0;
  confere(Math.abs(alturaCab - 48) <= 0.5, `${rotulo}: o cabeçalho tem 48 px (${arred(alturaCab)} px)`);
  const botoes = m.botoesDoCabecalho;
  const pequenos = botoes.filter((b) => b.larg < 44 - 0.01 || b.alt < 44 - 0.01).map((b) => `${b.rotulo} ${arred(b.larg)} x ${arred(b.alt)}`);
  confere(botoes.length > 0 && pequenos.length === 0, `${rotulo}: os botões do cabeçalho têm 44 x 44 ou mais (${pequenos.length ? 'pequenos: ' + pequenos.join(', ') : botoes.length + ' botões'})`);
  const cobertos = botoes.some((a, i) =>
    botoes.some((b, j) => j > i && a.esq < b.dir - 0.5 && b.esq < a.dir - 0.5 && a.topo < b.base - 0.5 && b.topo < a.base - 0.5),
  );
  confere(!cobertos, `${rotulo}: nenhum botão do cabeçalho cobre outro`);
  const itens = m.itens;
  const empilhados = itens.length > 0 && itens.every((it, i) => i === 0 || it.topo >= itens[i - 1].base - 0.5);
  confere(empilhados, `${rotulo}: um projeto por linha, sem um cobrir o outro (${itens.length} na lista)`);
  const foraDaTela = m.xs.filter((x) => !(x.esq >= -0.5 && x.dir <= m.tela + 0.5)).map((x) => x.rotulo);
  confere(m.xs.length > 0 && foraDaTela.length === 0, `${rotulo}: o "×" de todos os projetos inteiro na tela (${m.xs.length} "×"${foraDaTela.length ? ', fora: ' + foraDaTela.join(', ') : ''})`);
  const semToque = m.xs.filter((x) => !x.tocoNoProprio).map((x) => x.rotulo);
  confere(m.xs.length > 0 && semToque.length === 0, `${rotulo}: o toque no centro de cada "×" acha o próprio botão${semToque.length ? ' (não acha: ' + semToque.join(', ') + ')' : ''}`);
  confere(m.navRolagem <= 0, `${rotulo}: a lista dos abertos não rola na horizontal (${arred(m.navRolagem)} px)`);
}

// Pelo clique do DOM (não pelo toque do Playwright): o Playwright rola a faixa até o alvo antes de tocar, o que
// esconderia a falta de rolagem da própria faixa. Trocar de aba é o que o teste quer medir.
async function trocarPorClique(pagina, base) {
  await abrirListaSeCelular(pagina);
  await botaoDaAba(pagina, base, await temPendente(pagina, base)).evaluate((b) => b.click());
  await resumoDaTela(pagina);
  await pagina.waitForTimeout(400); // a rolagem da faixa (se houver) acontece depois do desenho
}

// O "×" da aba `base` pelo toque de verdade (o Playwright toca no centro, como o dedo).
async function tocarFechar(pagina, base) {
  await abrirListaSeCelular(pagina);
  try {
    await pagina.getByRole('button', { name: `Fechar ${base}`, exact: true }).tap({ timeout: 5_000 });
    return true;
  } catch (erro) {
    console.log(`  toque em "Fechar ${base}" não entrou: ${erro.message.split('\n')[0]}`);
    return false;
  }
}

const NOME_LONGO = 'cozinha-com-ilha-e-despensa-de-granito-importado';

// 14. Barra no celular: com 375, 393 e 430 px, o cabeçalho tem 48 px numa linha só (voltar, nome do projeto, desfazer,
//     refazer e Salvar). A lista dos abertos (aberta pelo nome) mostra um projeto por linha, com o "×" de cada um
//     inteiro na tela e com o toque achando o botão. Um projeto; um nome longo (com reticências na lista e no nome do
//     cabeçalho); três projetos com a troca para o último e a volta ao primeiro. Sem projeto aberto, a barra não ganha
//     linha vazia.
for (const largura of [375, 393, 430]) {
  await bloco(`barra no celular ${largura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await pagina.setInputFiles('input[type=file]', [
      arquivo('sala.axarq', EXEMPLO_BYTES),
      arquivo('quarto.axarq', EXEMPLO_BYTES),
      arquivo(`${NOME_LONGO}.axarq`, EXEMPLO_BYTES),
    ]);
    await esperarListaCom(pagina, ['sala', 'quarto', NOME_LONGO]);

    const lista = await medidasDaBarra(pagina);
    console.log(`  medida ${largura}: barra na lista, altura ${arred(lista.cabecalho?.altura)} px, sem faixa: ${lista.faixa === null}`);
    confere(lista.faixa === null, `${largura} px, sem projeto aberto: a faixa não aparece`);
    // Hoje a barra na lista tem 76 px a 375 (o rótulo "Abrir projetos (.axarq)" quebra dentro do botão) e 68 a 430.
    // A faixa fora da tela não pode fazer a barra crescer além disso.
    confere(lista.cabecalho.altura <= 76.5, `${largura} px, sem projeto aberto: a barra não cresce com a faixa fora (${arred(lista.cabecalho.altura)} px, até 76)`);
    confere(lista.rolagemHorizontal <= 0, `${largura} px, na lista: a página não rola na horizontal`);

    // Um projeto, nome curto.
    await abrirDaLista(pagina, 'sala');
    await resumoDaTela(pagina);
    const um = await medidasDaBarra(pagina);
    console.log(`  medida ${largura}: um projeto, barra ${arred(um.cabecalho.altura)} px, "×" de ${arred(um.fechar?.esq)} a ${arred(um.fechar?.dir)}`);
    confereBarra(um, `${largura} px, um projeto`);
    confereCelular(um, `${largura} px, um projeto`);
    await pagina.locator('header.barra').screenshot({ path: join(CAPTURAS, `barra-${largura}-um.png`) });
    await capturar(pagina, `barra-${largura}-um-pagina.png`);

    // Fechar sala (pelo toque) e deixar só o projeto de nome longo.
    await tocarFechar(pagina, 'sala');
    await pagina.waitForFunction(() => !document.querySelector('button.projeto-aberto-fechar[aria-label="Fechar sala"]'), null, { timeout: 20_000 });
    await abrirDaLista(pagina, NOME_LONGO);
    await resumoDaTela(pagina);
    const longo = await medidasDaBarra(pagina);
    const nomeLongo = await pagina.locator('.projeto-aberto.atual .projeto-aberto-nome').evaluate((el) => ({
      largura: el.getBoundingClientRect().width,
      dir: el.getBoundingClientRect().right,
      // As reticências são do texto do nome (o "•" fica fora dele, num <span> que não encolhe).
      reticencias: getComputedStyle(el.querySelector('.projeto-aberto-nome-texto')).textOverflow === 'ellipsis',
      cortado: el.querySelector('.projeto-aberto-nome-texto').scrollWidth > el.querySelector('.projeto-aberto-nome-texto').clientWidth,
    }));
    console.log(`  medida ${largura}: nome longo, "×" de ${arred(longo.fechar?.esq)} a ${arred(longo.fechar?.dir)}, nome ${arred(nomeLongo.largura)} px`);
    confereBarra(longo, `${largura} px, nome longo`);
    confereCelular(longo, `${largura} px, nome longo`);
    confere(nomeLongo.dir <= longo.fechar?.esq + 0.5, `${largura} px, nome longo: o nome não passa da borda esquerda do "×" (nome até ${arred(nomeLongo.dir)} px, "×" em ${arred(longo.fechar?.esq)} px)`);
    confere(nomeLongo.reticencias && nomeLongo.cortado, `${largura} px, nome longo: corta com reticências`);
    const nomeNoCabecalho = await pagina.locator('header.barra button.nome-do-projeto').evaluate((el) => {
      const texto = el.querySelector('.projeto-aberto-nome-texto');
      return {
        rotulo: el.getAttribute('aria-label'),
        reticencias: getComputedStyle(texto).textOverflow === 'ellipsis',
        cortado: texto.scrollWidth > texto.clientWidth,
      };
    });
    confere(nomeNoCabecalho.rotulo === `Projetos abertos: ${NOME_LONGO}`, `${largura} px, nome longo: o botão do nome tem o rótulo "Projetos abertos: nome"`);
    confere(nomeNoCabecalho.reticencias && nomeNoCabecalho.cortado, `${largura} px, nome longo: o nome do cabeçalho corta com reticências`);
    await pagina.locator('header.barra').screenshot({ path: join(CAPTURAS, `barra-${largura}-nome-longo.png`) });

    // Três projetos: a troca para o último e a volta ao primeiro (a faixa rola para mostrar a aba atual).
    await abrirDaLista(pagina, 'sala');
    await abrirDaLista(pagina, 'quarto');
    await resumoDaTela(pagina);
    confere((await abasDaFaixa(pagina)).length === 3, `${largura} px: três projetos abertos`);
    await trocarPorClique(pagina, NOME_LONGO);
    const primeiro = await medidasDaBarra(pagina);
    console.log(`  medida ${largura}: três, volta ao primeiro, faixa rolada ${arred(await pagina.locator('nav.projetos-abertos').evaluate((el) => el.scrollLeft))} px`);
    confereBarra(primeiro, `${largura} px, três projetos, aba do nome longo na frente`);
    confereCelular(primeiro, `${largura} px, três projetos, aba do nome longo na frente`);
    await pagina.locator('header.barra').screenshot({ path: join(CAPTURAS, `barra-${largura}-tres.png`) });
    await trocarPorClique(pagina, 'quarto');
    const ultimo = await medidasDaBarra(pagina);
    confereBarra(ultimo, `${largura} px, três projetos, troca para o último (quarto)`);
    confereCelular(ultimo, `${largura} px, três projetos, troca para o último (quarto)`);
    await trocarPorClique(pagina, 'sala');
    confereBarra(await medidasDaBarra(pagina), `${largura} px, três projetos, aba sala na frente`);
    await trocarPorClique(pagina, NOME_LONGO);
    const volta = await medidasDaBarra(pagina);
    confereBarra(volta, `${largura} px, três projetos, volta ao primeiro`);
    confereCelular(volta, `${largura} px, três projetos, volta ao primeiro`);

    // O toque no "×" da aba atual fecha a aba (ela não estava pendente).
    const tocou = await tocarFechar(pagina, NOME_LONGO);
    await pagina.waitForFunction(() => !document.querySelector('button.projeto-aberto-fechar[aria-label^="Fechar cozinha"]'), null, { timeout: 20_000 }).catch(() => {});
    confere(tocou && (await abasDaFaixa(pagina)).length === 2, `${largura} px: o toque no "×" da aba atual fecha a aba (restam ${(await abasDaFaixa(pagina)).length})`);
    confereBarra(await medidasDaBarra(pagina), `${largura} px, depois de fechar a aba do nome longo`);
  }, { largura });
}

// 15. Barra em 1180 px. (a) Na lista, com os três abertos: os itens numa linha, a barra até 72 px e os "×" inteiros na
//     tela. (b) Com um projeto na frente: a barra de uma linha até 72 px, a lista dos abertos em coluna com os três, e
//     o "×" de cada um inteiro na tela e tocável.
const naTela = (m) => m.xs.filter((x) => !(x.esq >= -0.5 && x.dir <= m.tela + 0.5)).map((x) => x.rotulo);
const emColuna = (m) => m.itens.length > 0 && m.itens.every((it, i) => i === 0 || it.topo >= m.itens[i - 1].base - 0.5);
await bloco('barra em 1180', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [
    arquivo('sala.axarq', EXEMPLO_BYTES),
    arquivo('quarto.axarq', EXEMPLO_BYTES),
    arquivo(`${NOME_LONGO}.axarq`, EXEMPLO_BYTES),
  ]);
  await esperarListaCom(pagina, ['sala', 'quarto', NOME_LONGO]);
  await abrirDaLista(pagina, 'sala');
  await abrirDaLista(pagina, 'quarto');
  await abrirDaLista(pagina, NOME_LONGO);
  await irParaLista(pagina);
  await pagina.waitForTimeout(400);
  const naLista = await medidasDaBarra(pagina);
  console.log(`  medida 1180: na lista com três, barra ${arred(naLista.cabecalho.altura)} px, itens numa linha: ${naLista.itensNumaLinha}`);
  confere(naLista.itensNumaLinha === true, '1180 px, na lista com três abertos: os itens da faixa numa linha só');
  confere(naLista.cabecalho.altura <= 72.5, `1180 px, na lista com três abertos: a barra numa linha (${arred(naLista.cabecalho.altura)} px, até 72)`);
  confere(naLista.xs.length === 3 && naTela(naLista).length === 0, `1180 px, na lista com três abertos: os três "×" inteiros na tela (fora: ${naTela(naLista).join(', ') || 'nenhum'})`);
  confere(naLista.rolagemHorizontal <= 0 && naLista.rolagemDaJanela === 0, '1180 px, na lista com três abertos: a página não rola na horizontal');

  // (b) Com um projeto na frente (o último aberto): a lista dos abertos (aberta pelo nome) em coluna.
  await abrirDaLista(pagina, NOME_LONGO);
  await resumoDaTela(pagina);
  const comUm = await medidasDaBarra(pagina);
  console.log(`  medida 1180: com um na frente, barra ${arred(comUm.cabecalho.altura)} px, itens em coluna: ${emColuna(comUm)}`);
  confereBarra(comUm, '1180 px, com um projeto na frente');
  confere(comUm.cabecalho.altura <= 72.5, `1180 px, com um projeto na frente: a barra de uma linha até 72 px (${arred(comUm.cabecalho.altura)} px)`);
  confere(comUm.itens.length === 3 && emColuna(comUm), '1180 px, com um projeto na frente: a lista dos abertos em coluna, com os três');
  confere(comUm.xs.length === 3 && naTela(comUm).length === 0, `1180 px, com um projeto na frente: o "×" de cada um inteiro na tela (fora: ${naTela(comUm).join(', ') || 'nenhum'})`);
  const semToque = comUm.xs.filter((x) => !x.tocoNoProprio).map((x) => x.rotulo);
  confere(comUm.xs.length === 3 && semToque.length === 0, `1180 px, com um projeto na frente: o toque no centro de cada "×" acha o próprio botão${semToque.length ? ' (não acha: ' + semToque.join(', ') + ')' : ''}`);
  await pagina.locator('header.barra').screenshot({ path: join(CAPTURAS, 'barra-1180-tres.png') });
}, { largura: 1180 });

// 16. Renomear sem salvar com a aba curta na frente, por último (375 px): o "•" aparece no botão do nome do cabeçalho
//     e na lista, e o "×" da aba da frente continua inteiro (na lista em coluna, o nome não empurra o "×" para fora).
await bloco('barra: renomear sem salvar com a aba da frente (375)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [
    arquivo('sala.axarq', EXEMPLO_BYTES),
    arquivo('quarto.axarq', EXEMPLO_BYTES),
    arquivo(`${NOME_LONGO}.axarq`, EXEMPLO_BYTES),
  ]);
  await esperarListaCom(pagina, ['sala', 'quarto', NOME_LONGO]);
  await abrirDaLista(pagina, NOME_LONGO);
  await abrirDaLista(pagina, 'sala');
  await abrirDaLista(pagina, 'quarto');
  await resumoDaTela(pagina);
  await pagina.waitForTimeout(400); // a rolagem da faixa (se houver) acontece depois do desenho
  const antes = await medidasDaBarra(pagina);
  confereBarra(antes, '375 px, três projetos, "quarto" (curto) na frente, antes de renomear');

  await renomearSemEsperar(pagina, 'Quarto de hóspedes da casa de praia');
  await pagina.waitForFunction(
    () => document.querySelector('.projeto-aberto.atual .projeto-aberto-nome')?.getAttribute('aria-label')?.includes('alterações não salvas'),
    null,
    { timeout: 20_000 },
  );
  await pagina.waitForTimeout(400);
  const depois = await medidasDaBarra(pagina);
  console.log(`  medida 375: renomeada sem salvar, "×" de ${arred(depois.fechar?.esq)} a ${arred(depois.fechar?.dir)}, faixa de ${arred(depois.faixa?.esq)} a ${arred(depois.faixa?.dir)}`);
  const noCabecalho = await pagina.locator('header.barra button.nome-do-projeto').evaluate((el) => ({ texto: el.textContent, rotulo: el.getAttribute('aria-label') }));
  confere(noCabecalho.texto.includes('•') && noCabecalho.rotulo.endsWith(', alterações não salvas'), '375 px: renomear sem salvar põe o "•" no botão do nome do cabeçalho');
  confere((await abasDaFaixa(pagina)).some((aba) => aba.atual && aba.pendente), '375 px: a aba da frente mostra o "•" na lista (alteração não salva)');
  confereBarra(depois, '375 px, renomeada sem salvar, "×" da aba atual');
  confereCelular(depois, '375 px, renomeada sem salvar');
  await pagina.locator('header.barra').screenshot({ path: join(CAPTURAS, 'barra-375-renomeada-pendente.png') });
}, { largura: 375 });

// O "•" do nome pendente dentro do botão `seletor`: a caixa do "•" e a do botão, o texto e o rótulo do botão.
async function bolinhaDo(pagina, seletor) {
  return pagina.locator(seletor).evaluate((el) => {
    const caminhar = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let no = caminhar.nextNode();
    while (no && !no.textContent.includes('•')) no = caminhar.nextNode();
    if (!no) return null;
    const r = document.createRange();
    r.selectNodeContents(no);
    const q = r.getBoundingClientRect();
    const b = el.getBoundingClientRect();
    const nomeCortado = el.querySelector('span') ?? el;
    return {
      esq: q.left,
      dir: q.right,
      topo: q.top,
      base: q.bottom,
      largura: q.width,
      botaoEsq: b.left,
      botaoDir: b.right,
      botaoTopo: b.top,
      botaoBase: b.bottom,
      texto: el.textContent,
      rotulo: el.getAttribute('aria-label'),
      reticencias: getComputedStyle(nomeCortado).textOverflow === 'ellipsis',
    };
  });
}

// 17. Nome longo com alteração pendente: o "•" inteiro dentro do botão da aba na lista e, a 375 px, dentro do botão do
//     nome do cabeçalho (não some nas reticências), a 375 e a 1180 px. O texto do botão ("nome •") e o rótulo de
//     acessibilidade ("nome, alterações não salvas") são os de sempre; o do cabeçalho é "Projetos abertos: nome, …".
//     Também confere a regra da faixa no @media (375 px) escrita com :has(), para o Safari antigo cair na barra de antes.
// O nome da faixa é o salvo: renomear sem salvar só acrescenta o "•".
for (const largura of [375, 1180]) {
  await bloco(`nome longo pendente ${largura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    await pagina.setInputFiles('input[type=file]', [arquivo(`${NOME_LONGO}.axarq`, EXEMPLO_BYTES), arquivo('sala.axarq', EXEMPLO_BYTES)]);
    await esperarListaCom(pagina, [NOME_LONGO, 'sala']);
    await abrirDaLista(pagina, NOME_LONGO);
    await resumoDaTela(pagina);
    await renomearSemEsperar(pagina, `${NOME_LONGO}-revisado`);
    await abrirListaSeCelular(pagina);
    await pagina.waitForFunction(
      () => document.querySelector('.projeto-aberto.atual .projeto-aberto-nome')?.getAttribute('aria-label')?.includes('alterações não salvas'),
      null,
      { timeout: 20_000 },
    );
    await pagina.waitForTimeout(400);

    const bolinha = await bolinhaDo(pagina, '.projeto-aberto.atual .projeto-aberto-nome');
    console.log(`  medida ${largura}: "•" de ${arred(bolinha?.esq)} a ${arred(bolinha?.dir)}, botão de ${arred(bolinha?.botaoEsq)} a ${arred(bolinha?.botaoDir)}`);
    confere(bolinha !== null && bolinha.largura > 0, `${largura} px, nome longo pendente: o "•" está no botão da aba`);
    confere(
      bolinha !== null &&
        bolinha.esq >= bolinha.botaoEsq - 0.5 &&
        bolinha.dir <= bolinha.botaoDir + 0.5 &&
        bolinha.topo >= bolinha.botaoTopo - 0.5 &&
        bolinha.base <= bolinha.botaoBase + 0.5,
      `${largura} px, nome longo pendente: o retângulo do "•" inteiro dentro do botão`,
    );
    confere(bolinha?.texto === `${NOME_LONGO} •`, `${largura} px, nome longo pendente: o texto do botão é "nome •" (${JSON.stringify(bolinha?.texto)})`);
    confere(bolinha?.rotulo === `${NOME_LONGO}, alterações não salvas`, `${largura} px, nome longo pendente: o rótulo de acessibilidade não mudou`);
    confere(bolinha?.reticencias === true, `${largura} px, nome longo pendente: o nome corta com reticências`);
    {
      const noCabecalho = await bolinhaDo(pagina, 'header.barra button.nome-do-projeto');
      confere(noCabecalho !== null && noCabecalho.largura > 0, `${largura} px, nome longo pendente, no cabeçalho: o "•" está no botão do nome`);
      confere(
        noCabecalho !== null &&
          noCabecalho.esq >= noCabecalho.botaoEsq - 0.5 &&
          noCabecalho.dir <= noCabecalho.botaoDir + 0.5 &&
          noCabecalho.topo >= noCabecalho.botaoTopo - 0.5 &&
          noCabecalho.base <= noCabecalho.botaoBase + 0.5,
        `${largura} px, nome longo pendente, no cabeçalho: o retângulo do "•" inteiro dentro do botão do nome`,
      );
      confere(noCabecalho?.texto === `${NOME_LONGO} •`, `${largura} px, nome longo pendente, no cabeçalho: o texto do botão é "nome •" (${JSON.stringify(noCabecalho?.texto)})`);
      confere(noCabecalho?.rotulo === `Projetos abertos: ${NOME_LONGO}, alterações não salvas`, `${largura} px, nome longo pendente, no cabeçalho: o rótulo é "Projetos abertos: nome, alterações não salvas"`);
      confere(noCabecalho?.reticencias === true, `${largura} px, nome longo pendente, no cabeçalho: o nome corta com reticências`);
    }
    await pagina.locator('header.barra').screenshot({ path: join(CAPTURAS, `barra-${largura}-longo-pendente.png`) });

    const medidas = await medidasDaBarra(pagina);
    console.log(`  medida ${largura}: barra ${arred(medidas.cabecalho.altura)} px`);
    confereBarra(medidas, `${largura} px, nome longo pendente`);
    if (largura === 375) confereCelular(medidas, '375 px, nome longo pendente');
    if (largura === 1180) {
      confere(medidas.cabecalho.altura <= 72.5, `1180 px, nome longo pendente: a barra segue com 72 px (${arred(medidas.cabecalho.altura)} px)`);
    }
    if (largura === 1180) {
      const colunaEmLista = emColuna(medidas) && medidas.itens.length === 1;
      confere(colunaEmLista, '1180 px, nome longo pendente: a lista dos abertos (aberta) em coluna, com o projeto');
      confere(medidas.xs.length === 1 && naTela(medidas).length === 0, `1180 px, nome longo pendente: os "×" inteiros na tela (fora: ${naTela(medidas).join(', ') || 'nenhum'})`);
      const tocoFora = medidas.xs.filter((x) => !x.tocoNoProprio).map((x) => x.rotulo);
      confere(medidas.xs.length === 1 && tocoFora.length === 0, `1180 px, nome longo pendente: o toque no centro de cada "×" acha o próprio botão${tocoFora.length ? ' (não acha: ' + tocoFora.join(', ') + ')' : ''}`);
    }
    if (largura === 375) {
      const seletores = await pagina.evaluate(() => {
        const saida = [];
        for (const folha of document.styleSheets) {
          let regras;
          try {
            regras = folha.cssRules;
          } catch {
            continue;
          }
          for (const regra of regras) {
            if (regra instanceof CSSMediaRule && /600px/.test(regra.media.mediaText)) {
              for (const filha of regra.cssRules) saida.push(filha.selectorText);
            }
          }
        }
        return saida;
      });
      confere(
        seletores.includes('.barra:has(> .projetos-abertos) .projetos-abertos'),
        `375 px: a regra da faixa no @media é ".barra:has(> .projetos-abertos) .projetos-abertos" (sem :has(), o Safari antigo ignora a regra toda e a barra fica como antes)`,
      );
    }
  }, { largura });
}

// --- Celular (contrato 2h, bloco B). Ajudantes dos toques no celular: o "Mais", a lista dos abertos e o renomear.
// Um projeto aberto cai na aba Planta: a barra de baixo e o "Mais" só existem no Croqui (`irParaCroqui`). O renomear
// pelo "Mais" fecha o painel: para renomear de novo, abre-se o "Mais" outra vez.

// Fecha a lista dos abertos pelo toque no nome do projeto (que a alterna), se ela está aberta.
async function fecharListaDeAbertos(pagina) {
  if (await pagina.locator('section.lista-de-abertos').isVisible().catch(() => false)) {
    await pagina.locator('button.nome-do-projeto').tap();
    await pagina.waitForSelector('section.lista-de-abertos', { state: 'hidden', timeout: 20_000 });
  }
}

// Abre a lista dos abertos pelo toque no nome do projeto, se ela está fechada.
async function abrirListaPeloToque(pagina) {
  if (!(await pagina.locator('section.lista-de-abertos').isVisible().catch(() => false))) {
    await pagina.locator('button.nome-do-projeto').tap();
  }
  await pagina.waitForSelector('section.lista-de-abertos', { state: 'visible', timeout: 20_000 });
}

// Toca na aba Croqui (se não é a da frente) e espera a barra de baixo e o Desfazer do cabeçalho.
async function irParaCroqui(pagina) {
  const croqui = pagina.getByRole('tab', { name: 'Croqui', exact: true });
  if ((await croqui.getAttribute('aria-selected')) !== 'true') await croqui.tap();
  await pagina.waitForSelector('header.barra-celular button[aria-label^="Desfazer"]', { state: 'attached', timeout: 30_000 });
}

// Abre o painel "Mais" pelo toque: fecha a lista dos abertos, vai ao Croqui e toca "Mais".
async function abrirMais(pagina) {
  await fecharListaDeAbertos(pagina);
  await irParaCroqui(pagina);
  await pagina.getByRole('button', { name: 'Mais', exact: true }).tap();
  await pagina.waitForSelector('.painel-mais', { state: 'visible', timeout: 20_000 });
}

// Fecha o "Mais" pelo botão "Fechar" dele. Se ele já fechou (o renomear fecha), não faz nada.
async function fecharMais(pagina) {
  if (!(await pagina.locator('.painel-mais').isVisible().catch(() => false))) return;
  await pagina.locator('.painel-acoes').getByRole('button', { name: 'Fechar', exact: true }).tap();
  await pagina.waitForSelector('.painel-mais', { state: 'hidden', timeout: 20_000 });
}

// Renomeia pelo campo do "Mais" (com o painel aberto): pelo botão "Renomear" tocado, ou pelo Enter (`enter: true`).
async function renomearPeloMais(pagina, nome, { enter = false } = {}) {
  const campo = pagina.locator('.renomear-do-mais input.campo');
  await campo.fill(nome);
  if (enter) await campo.press('Enter');
  else await pagina.locator('.renomear-do-mais').getByRole('button', { name: 'Renomear', exact: true }).tap();
}

// O campo do nome no "Mais" tem o foco? (Sem o campo, não tem.)
async function campoDoMaisComFoco(pagina) {
  return pagina.evaluate(() => {
    const campo = document.querySelector('.renomear-do-mais input.campo');
    return !!campo && campo === document.activeElement;
  });
}

// Espera um texto em alguma faixa da folha (aviso ou falha).
async function esperarFaixa(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction(
    (t) => [...document.querySelectorAll('.faixa-folha')].some((e) => e.textContent.includes(t)),
    texto,
    { timeout: limiteMs },
  );
}

// O botão do nome no cabeçalho com (ou sem) a alteração pendente.
async function esperarPendencia(pagina, pendente) {
  await pagina.waitForFunction(
    (p) => {
      const rotulo = document.querySelector('header.barra-celular button.nome-do-projeto')?.getAttribute('aria-label') ?? '';
      return rotulo.includes('alterações não salvas') === p;
    },
    pendente,
    { timeout: 30_000 },
  );
}

// O elemento está inteiro na janela, e o toque no centro dele acha ele (ou um filho dele). Não toca.
async function alvoTocavel(localizador) {
  return localizador.evaluate((el) => {
    const b = el.getBoundingClientRect();
    const alvo = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
    return {
      texto: (el.textContent ?? '').trim(),
      dentro: b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5,
      toca: !!alvo && (el === alvo || el.contains(alvo)),
    };
  });
}

// C1. Celular, 402 x 874: o "Salvar" do cabeçalho grava de verdade (e reabrir não pede recuperação); Desfazer e
//     Refazer só no croqui; o renomear pelo "Mais" (botão e Enter) diz o nome e não mexe no desenho; a falha ao
//     gravar o nome aparece na faixa do croqui.
await bloco('celular: cabeçalho grava e protege', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await esperarListaCom(pagina, ['sala']);
  await abrirDaLista(pagina, 'sala');
  await resumoDaTela(pagina);
  await fecharListaDeAbertos(pagina);

  // O projeto abre na Planta: o Croqui primeiro, para ver o cabeçalho do croqui.
  await irParaCroqui(pagina);
  const passos = () =>
    pagina.locator('header.barra-celular button[aria-label^="Desfazer"], header.barra-celular button[aria-label^="Refazer"]').count();
  const salvar = () => pagina.locator('header.barra-celular button.botao-salvar').count();
  confere((await passos()) === 2 && (await salvar()) === 1, 'celular, croqui: Desfazer, Refazer e Salvar no cabeçalho');
  await pagina.getByRole('tab', { name: 'Planta', exact: true }).tap();
  await resumoDaTela(pagina);
  confere((await passos()) === 0 && (await salvar()) === 1, 'celular, planta: sem Desfazer e Refazer, com Salvar');
  await pagina.getByRole('tab', { name: '3D', exact: true }).tap();
  await pagina.waitForSelector('header.barra-celular button.botao-salvar', { state: 'visible', timeout: 30_000 });
  confere((await passos()) === 0 && (await salvar()) === 1, 'celular, 3D: sem Desfazer e Refazer, com Salvar');
  await irParaCroqui(pagina);
  confere((await passos()) === 2, 'de volta ao croqui: Desfazer e Refazer voltam');

  // Renomear pelo "Mais": pelo botão, depois pelo Enter. O renomear fecha o "Mais": abre-se de novo para o Enter.
  await abrirMais(pagina);
  const paredes = (await resumoDaTela(pagina))['Paredes'];
  await renomearPeloMais(pagina, 'Sala Toque');
  await esperarFaixa(pagina, 'Projeto renomeado para “Sala Toque”.');
  confere(true, 'renomear pelo botão do Mais: aparece "Projeto renomeado para “Sala Toque”."');
  await abrirMais(pagina);
  await renomearPeloMais(pagina, 'Sala Enter', { enter: true });
  await esperarFaixa(pagina, 'Projeto renomeado para “Sala Enter”.');
  confere(true, 'renomear pelo Enter do Mais: aparece "Projeto renomeado para “Sala Enter”."');
  confere(!(await campoDoMaisComFoco(pagina)), 'Enter no campo do Mais: o campo perde o foco');
  await abrirMais(pagina);
  const depois = await resumoDaTela(pagina);
  confere(
    depois['Paredes'] === paredes && depois['Projeto'] === 'Sala Enter',
    `renomear pelo Mais não mexe no desenho (paredes ${paredes} -> ${depois['Paredes']}; nome ${depois['Projeto']})`,
  );

  // Salvar do cabeçalho grava de verdade: recarregar e reabrir traz o nome novo, sem recuperação.
  await fecharMais(pagina);
  await pagina.getByRole('button', { name: 'Salvar alterações', exact: true }).tap();
  await esperarPendencia(pagina, false);
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirDaLista(pagina, 'sala');
  const reaberta = await resumoDaTela(pagina);
  confere(reaberta['Projeto'] === 'Sala Enter', `Salvar do cabeçalho: depois de recarregar, o nome novo está lá (${reaberta['Projeto']})`);
  confere((await pagina.locator('section.recuperacao').count()) === 0, 'Salvar do cabeçalho: recarregar e reabrir não pede a recuperação');

  // Falha ao gravar o nome: a gravação para na próxima escrita. A falha tem de aparecer na faixa do croqui.
  await testeDoWorker(pagina, { falharProxima: 1 });
  await abrirMais(pagina);
  await renomearPeloMais(pagina, 'Sala Falha');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  await fecharMais(pagina);
  const falha = pagina.locator('.faixa-falha').first();
  await falha.waitFor({ state: 'visible', timeout: 20_000 });
  const textoDaFalha = await falha.innerText();
  confere(textoDaFalha.trim().length > 0, `falha ao gravar o nome aparece na faixa do croqui (${textoDaFalha.trim()})`);

  // Gravação já parada (etapa 2i): o segundo renomear fica só na memória, e a faixa diz que o nome mudou mas não está
  // protegido. A primeira falha chega depois, pelo aparelho; esta é a que o próprio renomear devolve.
  await abrirMais(pagina);
  await renomearPeloMais(pagina, 'Sala Segunda Falha');
  const naFalha = pagina.locator('.faixa-falha', { hasText: 'Nome alterado, mas ainda não protegido' }).first();
  const mostrouNaoProtegido = await naFalha.waitFor({ state: 'visible', timeout: 20_000 }).then(() => true, () => false);
  confere(mostrouNaoProtegido, 'gravação parada: renomear de novo põe "Nome alterado, mas ainda não protegido" na faixa do croqui');
  await fecharMais(pagina);
}, { largura: 402, altura: 874 });

// Celular, nome vazio pelo "Mais" (botão e Enter): ele diz "Dê um nome ao projeto.", o cabeçalho segue com o nome de
// antes, e o "Mais" fica aberto (etapa 2i).
await bloco('celular: nome vazio pelo Mais', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await esperarListaCom(pagina, ['sala']);
  await abrirDaLista(pagina, 'sala');
  await resumoDaTela(pagina);
  await fecharListaDeAbertos(pagina);
  await irParaCroqui(pagina);
  const nomeDoCabecalho = () => pagina.locator('header.barra-celular .nome-do-projeto .projeto-aberto-nome-texto').innerText();
  const nomeAntes = (await nomeDoCabecalho()).trim();
  const maisAberto = async () => pagina.locator('.painel-mais').isVisible().catch(() => false);
  const avisoDoNome = () =>
    pagina.locator('.painel-mais .painel-erro', { hasText: 'Dê um nome ao projeto.' }).first().waitFor({ state: 'visible', timeout: 5_000 }).then(() => true, () => false);

  // Pelo botão "Renomear", com espaços só: nada muda no cabeçalho, e o "Mais" continua aberto.
  await abrirMais(pagina);
  await renomearPeloMais(pagina, '   ');
  confere(await avisoDoNome(), 'nome vazio pelo botão: o "Mais" diz "Dê um nome ao projeto."');
  confere((await nomeDoCabecalho()).trim() === nomeAntes, `nome vazio pelo botão: o cabeçalho segue com "${nomeAntes}"`);
  confere(await maisAberto(), 'nome vazio pelo botão: o "Mais" fica aberto');

  // Pelo Enter, com o "Mais" ainda aberto (se ele fechou, abre de novo).
  if (!(await maisAberto())) await abrirMais(pagina);
  await renomearPeloMais(pagina, '', { enter: true });
  confere(await avisoDoNome(), 'nome vazio pelo Enter: o "Mais" diz "Dê um nome ao projeto."');
  confere((await nomeDoCabecalho()).trim() === nomeAntes, `nome vazio pelo Enter: o cabeçalho segue com "${nomeAntes}"`);
  confere(await maisAberto(), 'nome vazio pelo Enter: o "Mais" fica aberto');
  await pagina.locator('.renomear-do-mais input').fill('S');
  confere((await pagina.locator('.painel-mais .painel-erro').count()) === 0, 'nome vazio: a frase some ao digitar');
}, { largura: 402, altura: 874 });

// C2. Só leitura na segunda janela, em 402 x 874 e em 874 x 402: sem Salvar, sem campo Renomear no "Mais", com
//     "Exportar" funcionando e o aviso de só leitura visível.
for (const [largura, altura] of [[402, 874], [874, 402]]) {
  await bloco(`celular: só leitura ${largura} x ${altura}`, async (contexto, erros) => {
    const a = await paginaNova(contexto, erros);
    await a.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
    await esperarListaCom(a, ['sala']);
    await abrirDaLista(a, 'sala');
    await resumoDaTela(a);

    const b = await paginaNova(contexto, erros);
    await abrirDaLista(b, 'sala');
    await b.waitForSelector('.aviso:has-text("só leitura")', { state: 'visible', timeout: 30_000 });
    confere(true, `${largura} x ${altura}: o aviso de só leitura aparece na segunda janela`);
    confere((await b.locator('header.barra-celular button.botao-salvar').count()) === 0, `${largura} x ${altura}: só leitura, sem Salvar no cabeçalho`);

    await abrirMais(b);
    confere((await b.locator('.renomear-do-mais').count()) === 0 && (await b.locator('.painel-mais input.campo').count()) === 0, `${largura} x ${altura}: só leitura, sem campo Renomear no "Mais"`);
    const [download] = await Promise.all([
      b.waitForEvent('download', { timeout: 30_000 }),
      b.locator('.painel-mais').getByRole('button', { name: 'Exportar', exact: true }).tap(),
    ]);
    confere(download.suggestedFilename() === 'sala.axarq', `${largura} x ${altura}: só leitura, "Exportar" entrega o sala.axarq (${download.suggestedFilename()})`);
  }, { largura, altura });
}

// C3. Recuperação e gravação parada no celular, 402 x 874: a recuperação mostra o título e os botões tocáveis, com o
//     cabeçalho na tela; com a gravação parada, o aviso forte e "Exportar agora" tocáveis, também com o "Mais" aberto.
await bloco('celular: recuperação e gravação parada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala.axarq', EXEMPLO_BYTES)]);
  await esperarListaCom(pagina, ['sala']);
  await abrirDaLista(pagina, 'sala');
  await resumoDaTela(pagina);
  await abrirMais(pagina);
  await renomearPeloMais(pagina, 'Sala Recuperar');
  await esperarPendencia(pagina, true);
  await fecharMais(pagina);

  // Fechar sem salvar pelo "×" (a pergunta de fechar) e reabrir: a recuperação aparece.
  await fecharListaDeAbertos(pagina);
  await abrirListaPeloToque(pagina);
  await pagina.getByRole('button', { name: 'Fechar sala', exact: true }).tap();
  await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Fechar sem salvar', exact: true }).tap();
  await pagina.waitForFunction(() => !document.querySelector('button.projeto-aberto-fechar[aria-label="Fechar sala"]'), null, { timeout: 30_000 });
  await abrirDaLista(pagina, 'sala');
  await pagina.waitForSelector('section.recuperacao', { state: 'visible', timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `celular: a recuperação mostra o título (${titulo})`);
  confere(await pagina.locator('header.barra-celular').isVisible(), 'celular: a recuperação com o cabeçalho novo na tela');
  for (const nome of ['Recuperar', 'Descartar', 'Voltar à lista']) {
    const alvo = await alvoTocavel(pagina.locator('section.recuperacao').getByRole('button', { name: nome, exact: true }));
    confere(alvo.dentro && alvo.toca, `celular, recuperação: "${nome}" inteiro na janela e tocável (${JSON.stringify(alvo)})`);
  }
  await pagina.locator('section.recuperacao').getByRole('button', { name: 'Recuperar', exact: true }).tap();
  await pagina.waitForFunction(() => !document.querySelector('section.recuperacao'), null, { timeout: 30_000 });
  const recuperada = await resumoDaTela(pagina);
  confere(recuperada['Projeto'] === 'Sala Recuperar', `"Recuperar" pelo toque traz o nome das alterações (${recuperada['Projeto']})`);

  // Gravação parada: o renomear falha na escrita. Depois, com o "Mais" aberto de novo, "Exportar agora" tocável.
  await testeDoWorker(pagina, { falharProxima: 1 });
  await abrirMais(pagina);
  await renomearPeloMais(pagina, 'Sala Parada');
  await esperarErroForte(pagina, 'Não foi possível guardar neste aparelho');
  await abrirMais(pagina);
  const exportar = pagina.locator('.erro-forte button', { hasText: 'Exportar agora' }).first();
  const alvo = await alvoTocavel(exportar);
  confere(alvo.dentro && alvo.toca, `celular, gravação parada com o "Mais" aberto: "Exportar agora" inteiro e tocável (${JSON.stringify(alvo)})`);
  const [download] = await Promise.all([pagina.waitForEvent('download', { timeout: 30_000 }), exportar.tap()]);
  confere(download.suggestedFilename() === 'sala.axarq', `celular, gravação parada: "Exportar agora" entrega o sala.axarq (${download.suggestedFilename()})`);
}, { largura: 402, altura: 874 });

// C4. Lista dos abertos e pergunta de fechar por cima do "Mais", em 375 x 667 e 874 x 402. Quatro projetos: três
//     abertos (quarto alterado) e um fechado, para o "Abrir". Cada projeto, cada "×" e o "Abrir" da lista tocáveis;
//     o "×" do projeto alterado mostra a pergunta com os três botões inteiros e tocáveis.
//     (A conferência 47h completa, com "Iphone-fechar", fica em `parede.mjs`; esta cobre o mesmo na aba de abas.)
for (const [largura, altura] of [[375, 667], [874, 402]]) {
  await bloco(`celular 47h: lista e pergunta por cima do Mais ${largura} x ${altura}`, async (contexto, erros) => {
    const pagina = await paginaNova(contexto, erros);
    const nomes = ['sala', 'quarto', 'extra'];
    await pagina.setInputFiles('input[type=file]', nomes.map((n) => arquivo(`${n}.axarq`, EXEMPLO_BYTES)));
    await esperarListaCom(pagina, nomes);
    await abrirDaLista(pagina, 'sala');
    await resumoDaTela(pagina);
    await abrirDaLista(pagina, 'quarto');
    await resumoDaTela(pagina);
    await abrirMais(pagina);
    await renomearPeloMais(pagina, 'Quarto Alterado');
    await esperarPendencia(pagina, true);
    await fecharMais(pagina);
    await abrirDaLista(pagina, 'extra');
    await resumoDaTela(pagina);
    await abrirMais(pagina);
    confere((await pagina.locator('.painel-mais').count()) === 1, `${largura} x ${altura}: o "Mais" está aberto`);

    // Toque no nome abre a lista; cada projeto, cada "×" e o "Abrir" da lista tocáveis (sem tocar nos "×").
    await abrirListaPeloToque(pagina);
    for (const nome of nomes) {
      const aba = await alvoTocavel(botaoDaAba(pagina, nome, nome === 'quarto'));
      confere(aba.dentro && aba.toca, `${largura} x ${altura}: "${nome}" na lista inteiro e tocável (${JSON.stringify(aba)})`);
      const cruz = await alvoTocavel(pagina.getByRole('button', { name: `Fechar ${nome}`, exact: true }));
      confere(cruz.dentro && cruz.toca, `${largura} x ${altura}: o "×" de "${nome}" inteiro e tocável (${JSON.stringify(cruz)})`);
    }

    // O "×" do projeto alterado: a pergunta de fechar por cima do painel, com os três botões tocáveis.
    await pagina.getByRole('button', { name: 'Fechar quarto', exact: true }).tap();
    await pagina.locator('.confirmar-fechar').waitFor({ state: 'visible', timeout: 20_000 });
    for (const nome of ['Salvar e fechar', 'Fechar sem salvar', 'Cancelar']) {
      const alvo = await alvoTocavel(pagina.locator('.confirmar-fechar').getByRole('button', { name: nome, exact: true }));
      confere(alvo.dentro && alvo.toca, `${largura} x ${altura}: a pergunta de fechar tem "${nome}" inteiro e tocável (${JSON.stringify(alvo)})`);
    }
    await pagina.locator('.confirmar-fechar').getByRole('button', { name: 'Cancelar', exact: true }).tap();
    await pagina.waitForFunction(() => !document.querySelector('.confirmar-fechar'), null, { timeout: 20_000 });
    confere(true, `${largura} x ${altura}: "Cancelar" da pergunta a tira`);

    // O "Abrir…" da lista (o seletor de arquivo) inteiro e tocável. Só se confere o alvo: o toque abriria o seletor.
    await abrirListaPeloToque(pagina);
    const abrirArquivo = await alvoTocavel(pagina.locator('section.lista-de-abertos').getByText(/^Abrir/).first());
    confere(abrirArquivo.dentro && abrirArquivo.toca, `${largura} x ${altura}: o "Abrir…" da lista inteiro e tocável (${JSON.stringify(abrirArquivo)})`);
  }, { largura, altura });
}

await navegador.close();
servidor.close();

confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nteste dos vários projetos abertos no iPad: tudo certo');
