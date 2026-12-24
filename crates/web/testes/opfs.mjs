// Teste de navegador do armazenamento do iPad (T0-c3): o projeto fica guardado no OPFS do aparelho.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque) e confere:
//   importar -> aparece na lista -> recarregar -> continua na lista e abre igual;
//   renomear -> recarregar sem salvar -> oferece recuperação -> Recuperar -> nome novo;
//   salvar -> recarregar -> sem recuperação;
//   exportar (o download) -> o arquivo abre de novo como projeto, com o nome renomeado;
//   exportar pela lista -> os bytes são os que estão no OPFS (o último salvo);
//   apagar -> some da lista, do OPFS, e leva junto o temporário e as cópias do diário;
//   duas abas com o mesmo projeto -> a segunda abre só para leitura, e não apaga o projeto;
//   a segunda aba que abre depois do salvar da primeira vê o salvo (espelho fresco);
//   importar o mesmo arquivo em duas abas -> o segundo vai como "-2", sem sobrescrever;
//   nomes: NFD vira NFC, sem diferenciar maiúsculas, e limite em bytes;
//   "Guardando…" aparece enquanto o worker atrasa, e some depois ("Guardado");
//   falha de gravação (injetada no worker): o salvar mostra erro, a exportação de emergência sai,
//     e ao recarregar fica o projeto antigo com o diário (passos) ou o novo, nunca o antigo sem os passos;
//   falha do `move` (uma vez: o caminho de reserva apaga e tenta de novo; duas: o temporário abre na
//     próxima vez e a troca é completada);
//   "Voltar à lista" na recuperação deixa o diário como estava;
//   worker que não sobe (404) ou não responde (prazo de 10 s) -> mensagem e "Recarregar";
//   worker que morre depois de carregar -> o mesmo aviso forte da falha de gravação;
//   o `move` do diário falha duas vezes depois de guardado -> ao recarregar, a recuperação (com os 2
//     passos) ou o nome novo; nunca o antigo sem recuperação;
//   leitura atrasada 16,5 s -> o prazo vence só a leitura: nenhum "Não foi possível guardar";
//   gravação parada -> Projetos vai à lista sem perguntar (a alteração volta com a aba); Recarregar pede
//     confirmação na tela, com "Exportar agora";
//   posse que falha depois de concedida -> a outra aba abre o projeto com a posse de escrita;
//   só o temporário existe -> a lista exporta a cópia de reserva, e abrir completa a troca.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/opfs.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta da captura;
// padrão /tmp). Usa o Chromium do Playwright que já está instalado (não roda `playwright install`).
//
// As falhas e atrasos do worker vêm de mensagens de teste ({tipo: "teste"}) que este script envia
// pelo objeto Worker da página (guardado por um gancho antes de a página carregar). A casca nunca as manda.

import { createServer } from 'node:http';
import { createHash } from 'node:crypto';
import { readFile, writeFile, stat, mkdtemp } from 'node:fs/promises';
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

// Guarda cada Worker criado pela página (o do armazenamento é o único), para o teste lhe mandar
// mensagens de teste. Roda antes de qualquer script da página.
const GANCHO_WORKER = `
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

async function novoContexto(navegador, extra = {}) {
  const contexto = await navegador.newContext({ ...OPCOES_IPAD, ...extra });
  await contexto.addInitScript(GANCHO_WORKER);
  return contexto;
}

// Manda uma mensagem de teste ao worker da página (só o teste faz isso).
async function testeDoWorker(pagina, flags) {
  await pagina.evaluate((f) => window.__workers.at(-1).postMessage({ tipo: 'teste', ...f }), flags);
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

async function resumoDaTela(pagina) {
  await pagina.waitForSelector('.resumo', { timeout: 30_000 });
  await pagina.waitForFunction(() => document.querySelector('img.planta-img')?.complete, null, { timeout: 30_000 });
  const linhas = await pagina.$$eval('.resumo .linha', (els) =>
    els.map((el) => [el.querySelector('dt')?.textContent ?? '', el.querySelector('dd')?.textContent ?? '']),
  );
  return Object.fromEntries(linhas);
}

// Volta à lista se há um projeto aberto (o botão "Projetos" fica na barra do projeto).
async function irParaLista(pagina) {
  const voltar = pagina.locator('button:has-text("Projetos")').first();
  if (await voltar.isVisible().catch(() => false)) await voltar.click();
  await esperarLista(pagina);
}

// Fecha a aba do projeto `base` pelo "×" da faixa. "Projetos" não fecha a aba: é o "×" que solta a posse.
async function fecharAba(pagina, base) {
  await pagina.getByRole('button', { name: `Fechar ${base}`, exact: true }).click();
  await pagina.waitForFunction(
    (b) => ![...document.querySelectorAll('button.projeto-aberto-fechar')].some((e) => e.getAttribute('aria-label') === `Fechar ${b}`),
    base,
    { timeout: 10_000 },
  );
}

// Abre o primeiro projeto da lista (o mais recente).
async function abrirPrimeiro(pagina) {
  await pagina.locator('article.projeto').first().getByRole('button', { name: 'Abrir' }).click();
}

// A linha do projeto pelo nome na lista. O localizador é pelo nome, não pelo índice: a lista reordena
// quando um projeto é gravado, e um índice lido antes podia apontar para outro projeto.
async function linhaDe(pagina, base) {
  const textos = await pagina.locator('article.projeto h3').allInnerTexts();
  if (!textos.includes(base)) throw new Error(`sem a linha "${base}" (a lista tem: ${textos.join(', ')})`);
  return pagina.locator('article.projeto', { has: pagina.locator(`h3:text-is("${base}")`) });
}

async function importar(pagina, caminhoOuArquivo) {
  await esperarLista(pagina);
  const antes = await pagina.locator('article.projeto').count();
  await pagina.setInputFiles('input[type=file]', caminhoOuArquivo);
  // Espera a lista crescer (pode ser mais de uma linha, se a aba estava desatualizada).
  await pagina.waitForFunction((n) => document.querySelectorAll('article.projeto').length >= n + 1, antes, {
    timeout: 30_000,
  });
}

async function nomesNoOpfs(pagina) {
  return pagina.evaluate(async () => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos', { create: false });
    const nomes = [];
    for await (const [nome] of pasta.entries()) nomes.push(nome);
    return nomes.sort();
  });
}

// O SHA-256 de um arquivo do OPFS, calculado na própria página.
async function hashNoOpfs(pagina, nome) {
  return pagina.evaluate(async (n) => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    const arquivo = await (await pasta.getFileHandle(n)).getFile();
    const digest = await crypto.subtle.digest('SHA-256', await arquivo.arrayBuffer());
    return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
  }, nome);
}

// Cria (ou troca) um arquivo do OPFS direto da página de teste: simula um estado deixado pela queda.
async function escreverNoOpfs(pagina, nome, texto) {
  await pagina.evaluate(
    async ([n, t]) => {
      const raiz = await navigator.storage.getDirectory();
      const pasta = await raiz.getDirectoryHandle('projetos', { create: true });
      const escrita = await (await pasta.getFileHandle(n, { create: true })).createWritable();
      await escrita.write(t);
      await escrita.close();
    },
    [nome, texto],
  );
}

async function removerDoOpfs(pagina, nome) {
  await pagina.evaluate(async (n) => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    await pasta.removeEntry(n);
  }, nome);
}

async function baixarBytes(download) {
  const pastaTemp = await mkdtemp(join(tmpdir(), 'axiordos-export-'));
  const caminho = join(pastaTemp, download.suggestedFilename());
  await download.saveAs(caminho);
  return { nome: download.suggestedFilename(), bytes: await readFile(caminho) };
}

async function ehZip(bytes) {
  return bytes.length > 2 && bytes.subarray(0, 2).toString('latin1') === 'PK';
}

async function capturar(pagina, nome) {
  const caminho = join(CAPTURAS, nome);
  await pagina.screenshot({ path: caminho }).catch(() => {});
  console.log(`captura: ${caminho}`);
}

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true });
const errosGerais = [];

// Um bloco por contexto: cada um começa com o OPFS vazio.
// `errosEsperados`: o bloco derruba o worker (ou o serve com 404) de propósito; o console dele não conta.
async function bloco(nome, corpo, opcoes = {}) {
  const contexto = await novoContexto(navegador, opcoes.contexto ?? {});
  const erros = [];
  try {
    await corpo(contexto, erros);
  } catch (erro) {
    falhas.push(`excecao em "${nome}": ${erro.message}`);
    console.log(`FALHA excecao em "${nome}": ${erro.message}`);
  } finally {
    await contexto.close();
  }
  if (opcoes.errosEsperados) {
    console.log(`  (${erros.length} erro(s) de console esperados neste bloco, não contam)`);
  } else {
    errosGerais.push(...erros);
  }
}

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarLista(pagina);
  return pagina;
}

// Renomeia o projeto aberto e espera o worker confirmar.
async function renomearEEsperar(pagina, nome) {
  await pagina.locator('label.rotulo-campo input.campo').fill(nome);
  await pagina.click('button:has-text("Renomear")');
  await esperarRodape(pagina, 'Guardado só neste iPad');
}

// 1. Guardar, recarregar, renomear, recuperar, salvar, exportar, reimportar e apagar.
await bloco('guarda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.waitForSelector('text=Nenhum projeto guardado neste iPad', { timeout: 30_000 });
  confere(true, 'lista vazia no primeiro uso');

  await importar(pagina, EXEMPLO);
  const nomeLista = await pagina.locator('article.projeto h3').first().innerText();
  confere(nomeLista === 'exemplo-v22', `importar: aparece na lista com o nome do arquivo (${nomeLista})`);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  confere(true, 'rodape: "Guardado só neste iPad" depois da importação');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  confere((await pagina.locator('article.projeto').count()) === 1, 'recarregar: o projeto continua na lista');
  await abrirPrimeiro(pagina);
  let resumo = await resumoDaTela(pagina);
  confere(resumo['Paredes'] === '3', `recarregar: abre igual ao importado (paredes ${resumo['Paredes']})`);
  const nomeOriginal = resumo['Projeto'];

  await pagina.locator('label.rotulo-campo input.campo').fill('Obra Renomeada');
  await pagina.click('button:has-text("Renomear")');
  await pagina.waitForSelector('button:has-text("Salvar alterações")', { timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só neste iPad');
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `renomear: a tela mostra o nome novo (${resumo['Projeto']})`);

  // Sem salvar: recarrega e a recuperação oferece as alterações.
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `recuperação: oferece a alteração pendente ("${titulo}")`);
  await capturar(pagina, 'opfs-recuperacao.png');
  await pagina.click('button:has-text("Recuperar")');
  await pagina.waitForSelector('.resumo', { timeout: 30_000 });
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `recuperar: volta com o nome novo (${resumo['Projeto']})`);
  confere(nomeOriginal !== 'Obra Renomeada', 'o nome antes da recuperação era outro');

  await pagina.click('button:has-text("Salvar alterações")');
  await pagina.waitForSelector('button:has-text("Salvar alterações")', { state: 'detached', timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só neste iPad');
  confere(true, 'salvar: as alterações saem do rodapé de pendência');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  confere((await pagina.locator('section.recuperacao').count()) === 0, 'salvar -> recarregar: sem recuperação');
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `salvar -> recarregar: o nome salvo (${resumo['Projeto']})`);

  // Exportar pelo projeto aberto: o download, depois reimportado como outro projeto.
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.acoes-projeto button:has-text("Exportar")'),
  ]);
  const { nome: nomeArquivo, bytes: exportado } = await baixarBytes(download);
  confere(nomeArquivo === 'exemplo-v22.axarq', `exportar: nome do arquivo (${nomeArquivo})`);
  confere(await ehZip(exportado), 'exportar: os bytes são um ZIP (.axarq)');
  const caminhoExportado = join(await mkdtemp(join(tmpdir(), 'axiordos-reimport-')), nomeArquivo);
  await writeFile(caminhoExportado, exportado);

  await irParaLista(pagina);
  // Exportar pela lista: os bytes são os do OPFS (o último salvo), e a tela diz isso.
  const hashAntes = await hashNoOpfs(pagina, 'exemplo-v22.axarq');
  const [downloadDaLista] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    (await linhaDe(pagina, 'exemplo-v22')).getByRole('button', { name: 'Exportar' }).click(),
  ]);
  const daLista = await baixarBytes(downloadDaLista);
  const hashDaLista = createHash('sha256').update(daLista.bytes).digest('hex');
  confere(hashDaLista === hashAntes, 'exportar pela lista: os bytes são os do OPFS (o último salvo)');
  confere(daLista.nome === 'exemplo-v22.axarq', `exportar pela lista: nome do arquivo (${daLista.nome})`);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await pagina.waitForFunction(() => document.querySelector('p.aviso[role=status]')?.textContent?.includes('ficam de fora'), null, {
    timeout: 20_000,
  });
  confere(true, 'exportar pela lista: a tela diz que o não salvo fica de fora');

  await pagina.setInputFiles('input[type=file]', caminhoExportado);
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 2, null, { timeout: 30_000 });
  await linhaDe(pagina, 'exemplo-v22-2').then((linha) => linha.getByRole('button', { name: 'Abrir' }).click());
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Renomeada', `exportado e reimportado abre com o nome salvo (${resumo['Projeto']})`);
  confere(resumo['Paredes'] === '3', 'exportado e reimportado: mesmas paredes');

  // Apagar a cópia: some da lista e do OPFS.
  await irParaLista(pagina);
  // A cópia ficou aberta numa aba (Projetos não fecha): fechar a aba solta a posse, e aí dá para apagar.
  await fecharAba(pagina, 'exemplo-v22-2');
  const copia = await linhaDe(pagina, 'exemplo-v22-2');
  await copia.getByRole('button', { name: 'Apagar' }).click();
  await pagina.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 1, null, { timeout: 20_000 });
  confere(true, 'apagar: "exemplo-v22-2" sai da lista');
  const nomes = await nomesNoOpfs(pagina);
  confere(!nomes.some((n) => n.startsWith('exemplo-v22-2.')), `apagar: nenhum arquivo de "exemplo-v22-2" sobra no OPFS (${nomes.join(', ')})`);
  confere(nomes.includes('exemplo-v22.axarq'), 'apagar: o outro projeto continua no OPFS');
  await capturar(pagina, 'opfs-lista.png');
}, {});

// 2. Duas abas com o mesmo projeto: a segunda abre só para leitura e não consegue apagá-lo.
await bloco('duas abas', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await abrirPrimeiro(a);
  await resumoDaTela(a);
  confere((await a.locator('button:has-text("Renomear")').count()) === 1, 'aba A: pode renomear (é a dona do projeto)');

  const b = await paginaNova(contexto, erros);
  await abrirPrimeiro(b);
  await resumoDaTela(b);
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 20_000 });
  confere(true, 'aba B: aviso "aberto em outra janela" (só leitura)');
  confere((await b.locator('button:has-text("Renomear")').count()) === 0, 'aba B: sem renomear');
  confere((await b.locator('button:has-text("Salvar")').count()) === 0, 'aba B: sem salvar');
  confere((await b.locator('.resumo').count()) === 1, 'aba B: o projeto aparece mesmo assim');
  await capturar(b, 'opfs-so-leitura.png');

  // B fecha a aba dela (solta a posse de leitura): a lista deixa apagar, e o worker é quem recusa.
  await fecharAba(b, 'exemplo-v22');
  const linha = await linhaDe(b, 'exemplo-v22');
  await linha.getByRole('button', { name: 'Apagar' }).click();
  await b.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await b.waitForSelector('.erro:has-text("aberto em outra janela")', { timeout: 20_000 });
  confere(true, 'aba B: não apaga o projeto que a aba A tem aberto');
  confere((await nomesNoOpfs(b)).includes('exemplo-v22.axarq'), 'aba B: o arquivo continua no OPFS');
}, {});

// 3. O espelho velho: a aba B abriu o projeto antes de A salvar. Depois de A soltar, B abre e vê o
//    salvo, e o que B salva depois é visto pela aba C.
await bloco('espelho velho', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await abrirPrimeiro(a);
  await resumoDaTela(a);

  const b = await paginaNova(contexto, erros);
  await abrirPrimeiro(b);
  await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 20_000 });

  await renomearEEsperar(a, 'Obra A1');
  await a.click('button:has-text("Salvar alterações")');
  await a.waitForSelector('button:has-text("Salvar alterações")', { state: 'detached', timeout: 20_000 });
  await esperarRodape(a, 'Guardado só neste iPad');
  // A fecha a aba (solta a posse). "Projetos" não fecha, então é o "×" que libera o projeto.
  await fecharAba(a, 'exemplo-v22');

  // B fecha a aba dela e abre de novo: ganha a posse e carrega o que está no aparelho agora.
  await fecharAba(b, 'exemplo-v22');
  await abrirPrimeiro(b);
  const resumoB = await resumoDaTela(b);
  confere(resumoB['Projeto'] === 'Obra A1', `espelho velho: B abre com o salvo pela A (${resumoB['Projeto']})`);
  confere((await b.locator('button:has-text("Renomear")').count()) === 1, 'espelho velho: B agora pode salvar');
  await renomearEEsperar(b, 'Obra B2');
  await b.click('button:has-text("Salvar alterações")');
  await b.waitForSelector('button:has-text("Salvar alterações")', { state: 'detached', timeout: 20_000 });
  await esperarRodape(b, 'Guardado só neste iPad');
  await irParaLista(b);

  const c = await paginaNova(contexto, erros);
  await abrirPrimeiro(c);
  const resumoC = await resumoDaTela(c);
  confere(resumoC['Projeto'] === 'Obra B2', `espelho velho: a aba C vê o que B salvou (${resumoC['Projeto']})`);
  confere((await c.locator('section.recuperacao').count()) === 0, 'espelho velho: nenhuma alteração perdida (sem recuperação)');
}, {});

// 4. Importar o mesmo arquivo em duas abas: a segunda não sobrescreve a primeira.
await bloco('importar em duas abas', async (contexto, erros) => {
  const a = await paginaNova(contexto, erros);
  const b = await paginaNova(contexto, erros);
  await importar(a, EXEMPLO);
  await importar(b, EXEMPLO);
  const nomes = await a.locator('article.projeto h3').allInnerTexts();
  confere(nomes.includes('exemplo-v22') && nomes.includes('exemplo-v22-2'), `importar em duas abas: dois projetos (${nomes.join(', ')})`);
  await esperarRodape(b, 'Guardado só neste iPad');
  const texto = await b.locator('p.aviso[role=status]').innerText().catch(() => '');
  confere(texto.includes('já estava em uso'), `importar em duas abas: a segunda diz o nome novo ("${texto}")`);
}, {});

// 5. Nomes: NFD vira NFC, sem diferenciar maiúsculas e com limite em bytes.
await bloco('nomes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const decomposto = 'Move\u0301is Sa\u0303o Joa\u0303o.axarq';
  await importar(pagina, { name: decomposto, mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  const primeiro = await pagina.locator('article.projeto h3').first().innerText();
  confere(primeiro === 'Movéis-São-João', `nome NFD: vira NFC na lista (${primeiro})`);

  await importar(pagina, { name: 'exemplo-v22.axarq', mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  await importar(pagina, { name: 'EXEMPLO-V22.axarq', mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  const nomes = await pagina.locator('article.projeto h3').allInnerTexts();
  confere(nomes.includes('EXEMPLO-V22-2'), `nome livre sem diferenciar maiúsculas: "EXEMPLO-V22" ganha sufixo (${nomes.join(', ')})`);

  const longo = '𝒜'.repeat(60) + '.axarq';
  await importar(pagina, { name: longo, mimeType: 'application/octet-stream', buffer: await readFile(EXEMPLO) });
  const nomeLongo = (await pagina.locator('article.projeto h3').allInnerTexts()).find((n) => n.startsWith('𝒜'));
  confere(nomeLongo && Buffer.byteLength(nomeLongo) <= 80, `limite em bytes: o nome tem ${Buffer.byteLength(nomeLongo ?? '')} bytes`);
  await esperarRodape(pagina, 'Guardado só neste iPad');
}, {});

// 6. "Guardando…" de verdade: o worker atrasado mantém o aviso até as operações chegarem.
await bloco('guardando', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await esperarRodape(pagina, 'Guardado só neste iPad');
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);

  await testeDoWorker(pagina, { atrasoMs: 1500 });
  await pagina.locator('label.rotulo-campo input.campo').fill('Obra Lenta');
  await pagina.click('button:has-text("Renomear")');
  await esperarRodape(pagina, 'Guardando…', 3_000);
  confere(true, 'Guardando…: aparece logo depois de renomear (worker atrasado)');
  await esperarRodape(pagina, 'Guardado só neste iPad', 30_000);
  confere(true, 'Guardando… -> Guardado só neste iPad, quando o worker confirma');

  await pagina.click('button:has-text("Salvar alterações")');
  await esperarRodape(pagina, 'Guardando…', 3_000);
  await capturar(pagina, 'opfs-guardando.png');
  confere(true, 'Guardando…: aparece ao salvar');
  await esperarRodape(pagina, 'Guardado só neste iPad', 40_000);
  await testeDoWorker(pagina, { atrasoMs: 0 });
}, {});

// 7. Falha de gravação injetada no worker: o salvar mostra erro, a exportação de emergência sai, e a
//    recarga deixa o projeto antigo com o diário (os passos) ou o novo, nunca o antigo sem os passos.
await bloco('falha ao salvar (o arquivo principal falha)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Falha');

  await testeDoWorker(pagina, { falharProxima: 1 });
  await pagina.click('button:has-text("Salvar alterações")');
  await esperarErroForte(pagina, 'Não foi possível guardar neste iPad');
  confere(true, 'falha ao salvar: aviso forte "Não foi possível guardar neste iPad"');
  confere((await pagina.locator('footer.rodape').innerText()).includes('Não foi possível guardar'), 'falha ao salvar: o rodapé também diz');
  await capturar(pagina, 'opfs-erro.png');

  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar agora")'),
  ]);
  const emergencia = await baixarBytes(download);
  confere(await ehZip(emergencia.bytes), 'falha ao salvar: "Exportar agora" entrega um .axarq');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `recarregar: o projeto antigo e o diário com o passo ("${titulo}")`);
  await pagina.click('button:has-text("Recuperar")');
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Falha', `recarregar: a alteração do diário volta (${resumo['Projeto']})`);
}, {});

// 7b. A falha vem depois do arquivo principal: o novo arquivo e o diário antigo. Recarregar mostra o
//     novo (o diário antigo fica guardado de lado, com aviso), sem perder nada.
await bloco('falha ao salvar (o diário falha)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Diario');

  await testeDoWorker(pagina, { falharProxima: 2 });
  await pagina.click('button:has-text("Salvar alterações")');
  await esperarErroForte(pagina, 'Não foi possível guardar neste iPad');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Diario', `o diário falha: o arquivo novo é o que abre (${resumo['Projeto']})`);
  confere((await pagina.locator('section.recuperacao').count()) === 0, 'o diário falha: sem recuperação (o novo já tem tudo)');
  const aviso = await pagina.locator('.avisos').innerText().catch(() => '');
  confere(aviso.includes('ficaram guardadas neste iPad'), `o diário falha: o diário antigo fica guardado com aviso ("${aviso}")`);
}, {});

// 8. Falha do `move` (a troca do temporário pelo definitivo). Uma vez: o caminho de reserva apaga o
//    definitivo e tenta de novo, e o salvar dá certo. Duas: o temporário fica, e a abertura usa ele
//    e completa a troca.
await bloco('move', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);

  await renomearEEsperar(pagina, 'Obra Movida');
  await testeDoWorker(pagina, { falharMove: 1 });
  await pagina.click('button:has-text("Salvar alterações")');
  await pagina.waitForSelector('button:has-text("Salvar alterações")', { state: 'detached', timeout: 20_000 });
  await esperarRodape(pagina, 'Guardado só neste iPad');
  confere((await pagina.locator('.erro-forte').count()) === 0, 'move uma vez: o salvar dá certo (apaga e tenta de novo)');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  let resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Movida', `move uma vez: o salvo abre com o nome novo (${resumo['Projeto']})`);

  await renomearEEsperar(pagina, 'Obra Dupla');
  await testeDoWorker(pagina, { falharMove: 2 });
  await pagina.click('button:has-text("Salvar alterações")');
  await esperarErroForte(pagina, 'Não foi possível guardar neste iPad');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Dupla', `move duas vezes: o temporário abre com o nome novo (${resumo['Projeto']})`);
  const aviso = await pagina.locator('.avisos').innerText().catch(() => '');
  confere(aviso.includes('cópia de reserva'), `move duas vezes: a abertura avisa que usou a reserva ("${aviso}")`);
  const nomes = await nomesNoOpfs(pagina);
  confere(nomes.includes('exemplo-v22.axarq') && !nomes.includes('exemplo-v22.axarq.tmp'), `move duas vezes: a troca foi completada (${nomes.join(', ')})`);
}, {});

// 8c. O `move` do diário falha duas vezes depois de os passos estarem guardados. Ao recarregar, a
//     recuperação ainda é oferecida com os dois passos (o temporário do diário vira o diário na posse),
//     ou o nome novo já está aplicado. Nunca o nome antigo sem a recuperação.
await bloco('move do diário duas vezes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Passo Um');
  await renomearEEsperar(pagina, 'Passo Dois');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 2 alterações não salvas/.test(titulo), `diário com 2 passos: a recuperação oferece os 2 ("${titulo}")`);

  await testeDoWorker(pagina, { falharMove: 2 });
  await pagina.click('button:has-text("Recuperar")');
  await esperarErroForte(pagina, 'Não foi possível guardar neste iPad');
  confere(true, 'move do diário duas vezes: a recuperação para com o aviso forte');

  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao, .resumo', { timeout: 30_000 });
  if ((await pagina.locator('section.recuperacao').count()) > 0) {
    const titulo2 = await pagina.locator('section.recuperacao h2').innerText();
    confere(/Há 2 alterações não salvas/.test(titulo2), `recarregar: a recuperação ainda tem os 2 passos ("${titulo2}")`);
    await pagina.click('button:has-text("Recuperar")');
  } else {
    confere(true, 'recarregar: sem recuperação, então o nome novo já tem de estar aplicado');
  }
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Passo Dois', `recarregar: o nome novo fica (${resumo['Projeto']})`);
}, {});

// 8d. Uma leitura (a lista, ao voltar aos projetos) atrás de uma gravação de 16,5 s: o prazo vence só
//     a leitura. Nenhum "Não foi possível guardar": a gravação continua e chega ao aparelho.
await bloco('leitura atrasada não para a gravação', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { atrasoMs: 16_500 });
  await pagina.locator('label.rotulo-campo input.campo').fill('Obra Lenta');
  await pagina.click('button:has-text("Renomear")');
  await pagina.locator('button:has-text("Projetos")').first().click();
  // A leitura da lista espera atrás da gravação e vence o prazo de 15 s; a gravação termina depois.
  await pagina.waitForTimeout(16_000);
  const forte = await pagina.locator('.erro-forte').count();
  confere(forte === 0, 'leitura atrasada: nenhum aviso forte "Não foi possível guardar"');
  await esperarRodape(pagina, 'Guardado só neste iPad', 30_000);
  await testeDoWorker(pagina, { atrasoMs: 0 });
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  // O renomear não foi salvo: ao recarregar, a recuperação oferece a alteração, que chegou ao aparelho.
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  const titulo = await pagina.locator('section.recuperacao h2').innerText();
  confere(/Há 1 alteração não salva/.test(titulo), `leitura atrasada: a alteração chegou ao diário (${titulo})`);
  await pagina.click('button:has-text("Recuperar")');
  const resumo = await resumoDaTela(pagina);
  confere(resumo['Projeto'] === 'Obra Lenta', `leitura atrasada: a gravação chegou ao aparelho (${resumo['Projeto']})`);
}, {});

// 8e. Com a gravação parada e alterações só na memória, "Projetos" vai à lista sem perguntar, e a alteração
//     volta com a aba (a aba guarda o projeto em memória). "Recarregar" pede confirmação na tela, com
//     "Exportar agora" ao lado. "Cancelar" volta ao projeto aberto.
await bloco('saída com a gravação parada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  const confirmacao = 'Há alterações só na memória';

  await testeDoWorker(pagina, { falharProxima: 1 });
  await pagina.locator('label.rotulo-campo input.campo').fill('Obra Parada');
  await pagina.click('button:has-text("Renomear")');
  await esperarErroForte(pagina, 'Não foi possível guardar neste iPad');

  await pagina.locator('button:has-text("Projetos")').first().click();
  await esperarLista(pagina);
  confere(!(await textoDoErroForte(pagina)).includes(confirmacao), 'Projetos com a gravação parada: vai à lista sem perguntar');
  await pagina.locator('button.projeto-aberto-nome').first().click();
  await pagina.waitForSelector('.resumo', { timeout: 20_000 });
  const volta = await resumoDaTela(pagina);
  confere(volta['Projeto'] === 'Obra Parada', `voltar à aba: a alteração só na memória continua lá (${volta['Projeto']})`);
  confere(
    (await pagina.getByRole('button', { name: 'exemplo-v22, alterações não salvas', exact: true }).count()) === 1,
    'voltar à aba: a faixa mostra o "•" da alteração não salva',
  );
  // Mais forte que antes: o aviso forte continua na tela com o "Exportar agora", porque a alteração segue só
  // na memória (ir à lista não a tirou dali).
  confere(
    (await pagina.locator('.erro-forte button:has-text("Exportar agora")').count()) === 1,
    'voltar à aba: o aviso forte continua com "Exportar agora" (a alteração segue só na memória)',
  );

  await pagina.locator('.erro-forte button:has-text("Recarregar")').click();
  await esperarErroForte(pagina, confirmacao, 5_000);
  confere(true, 'Recarregar pede confirmação na tela');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte .confirmar button:has-text("Exportar agora")'),
  ]);
  confere(await ehZip((await baixarBytes(download)).bytes), 'confirmação: "Exportar agora" ao lado entrega o .axarq');
  await pagina.locator('.erro-forte button:has-text("Cancelar")').click();
  confere(!(await textoDoErroForte(pagina)).includes(confirmacao), 'Cancelar: a confirmação some');

  await pagina.locator('.erro-forte button:has-text("Recarregar")').click();
  await esperarErroForte(pagina, confirmacao, 5_000);
  confere(true, 'Recarregar com a gravação parada: pede confirmação');
  await pagina.locator('.erro-forte button:has-text("Sair sem exportar")').click();
  await esperarLista(pagina);
  confere(true, '"Sair sem exportar" recarrega a página');
}, {});

// 8f. A posse falha depois de concedida: a aba solta o lock, e outra aba abre o projeto para escrever.
await bloco('posse que falha depois de concedida', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await testeDoWorker(pagina, { falharPosse: 1 });
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('p.erro[role="alert"]', { timeout: 30_000 });
  confere(true, 'posse que falha: a lista mostra o erro');

  const outra = await paginaNova(contexto, erros);
  await abrirPrimeiro(outra);
  await outra.waitForSelector('.resumo', { timeout: 30_000 });
  const so_leitura = await outra.locator('p.aviso:has-text("só leitura")').count();
  confere(so_leitura === 0, 'posse que falha: a outra aba abre com a posse de escrita (o lock foi solto)');
}, {});

// 8g. Só o temporário de uma troca existe (o definitivo sumiu): a lista mostra o projeto e exporta o
//     temporário, a cópia de reserva. Abrir o projeto completa a troca.
await bloco('exportar a cópia de reserva', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await pagina.evaluate(async () => {
    const raiz = await navigator.storage.getDirectory();
    const pasta = await raiz.getDirectoryHandle('projetos');
    const bytes = await (await (await pasta.getFileHandle('exemplo-v22.axarq')).getFile()).arrayBuffer();
    const escrita = await (await pasta.getFileHandle('exemplo-v22.axarq.tmp', { create: true })).createWritable();
    await escrita.write(bytes);
    await escrita.close();
    await pasta.removeEntry('exemplo-v22.axarq');
  });
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    (await linhaDe(pagina, 'exemplo-v22')).getByRole('button', { name: 'Exportar' }).click(),
  ]);
  confere(await ehZip((await baixarBytes(download)).bytes), 'só o temporário: a lista exporta a cópia de reserva (um .axarq)');
  const aviso = await pagina.locator('p[role="status"]').innerText().catch(() => '');
  confere(aviso.includes('cópia de reserva'), `só o temporário: a tela diz que exportou a reserva ("${aviso}")`);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  const nomes = await nomesNoOpfs(pagina);
  confere(nomes.includes('exemplo-v22.axarq') && !nomes.includes('exemplo-v22.axarq.tmp'), `só o temporário: abrir completa a troca (${nomes.join(', ')})`);
}, {});

// 9. Apagar leva junto o temporário e as cópias do diário; "Voltar à lista" deixa o diário como estava.
await bloco('apagar e voltar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await escreverNoOpfs(pagina, 'exemplo-v22.axarq.tmp', 'sobra de uma troca');
  await escreverNoOpfs(pagina, 'exemplo-v22.recuperacao.outra-gravacao.2026-01-01T00-00-00-1', 'copia');
  await irParaLista(pagina);
  await (await linhaDe(pagina, 'exemplo-v22')).getByRole('button', { name: 'Apagar' }).click();
  await pagina.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
  await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 0, null, { timeout: 20_000 });
  const nomes = await nomesNoOpfs(pagina);
  confere(!nomes.some((n) => n.startsWith('exemplo-v22')), `apagar: nada do projeto sobra (temporário e cópias incluídos): ${nomes.join(', ')}`);

  // Voltar à lista na recuperação.
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await renomearEEsperar(pagina, 'Obra Volta');
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  await pagina.click('button:has-text("Voltar à lista")');
  await esperarLista(pagina);
  confere(true, 'recuperação: "Voltar à lista" leva à lista');
  await abrirPrimeiro(pagina);
  await pagina.waitForSelector('section.recuperacao', { timeout: 30_000 });
  confere(true, 'recuperação: voltar não mexe no diário (a recuperação continua oferecida)');
}, {});

// 10. O worker não sobe (404) ou não responde (prazo): a tela diz e oferece recarregar.
await bloco('worker não sobe', async (contexto, erros) => {
  await contexto.route('**/opfs-worker.js', (rota) => rota.fulfill({ status: 404, contentType: 'text/plain', body: 'nao encontrado' }));
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarErroForte(pagina, 'Não foi possível preparar o armazenamento', 30_000);
  confere(true, 'worker 404: a tela diz que não foi possível preparar o armazenamento');
  confere((await pagina.locator('.erro-forte button:has-text("Recarregar")').count()) === 1, 'worker 404: oferece "Recarregar"');
}, { contexto: { serviceWorkers: 'block' }, errosEsperados: true });

await bloco('worker sem resposta', async (contexto, erros) => {
  await contexto.route('**/opfs-worker.js', (rota) =>
    rota.fulfill({ status: 200, contentType: 'text/javascript', body: 'self.onmessage = () => {};' }),
  );
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  const inicio = Date.now();
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarErroForte(pagina, 'não respondeu a tempo', 40_000);
  const decorrido = Date.now() - inicio;
  confere(decorrido >= 9_000 && decorrido < 30_000, `worker sem resposta: a tela desiste no prazo (${Math.round(decorrido / 1000)} s)`);
}, { contexto: { serviceWorkers: 'block' }, errosEsperados: true });

// 11. O worker morre depois de carregar: o mesmo aviso forte, e o que estava guardado sai pela
//     exportação de emergência.
await bloco('worker morre', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await importar(pagina, EXEMPLO);
  await abrirPrimeiro(pagina);
  await resumoDaTela(pagina);
  await testeDoWorker(pagina, { morrer: true });
  await esperarErroForte(pagina, 'Não foi possível guardar neste iPad', 30_000);
  confere(true, 'worker morreu: o aviso forte aparece');
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    pagina.click('.erro-forte button:has-text("Exportar agora")'),
  ]);
  confere(await ehZip((await baixarBytes(download)).bytes), 'worker morreu: "Exportar agora" entrega o .axarq');
}, { errosEsperados: true });

await navegador.close();
servidor.close();

confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nteste do armazenamento do iPad: tudo certo');
