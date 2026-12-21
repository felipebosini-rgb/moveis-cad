// Teste de navegador do armazenamento do iPad (T0-c3): o projeto fica guardado no OPFS do aparelho.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque) e confere:
//   importar -> aparece na lista -> recarregar -> continua na lista e abre igual;
//   renomear -> recarregar sem salvar -> oferece recuperação -> Recuperar -> nome novo;
//   salvar -> recarregar -> sem recuperação;
//   exportar (o download) -> o arquivo abre de novo como projeto, com o nome renomeado;
//   apagar -> some da lista e do OPFS;
//   duas abas com o mesmo projeto -> a segunda abre só para leitura.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/opfs.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist) e AXIORDOS_CAPTURAS (pasta da captura;
// padrão /tmp). Usa o Chromium do Playwright que já está instalado (não roda `playwright install`).

import { createServer } from 'node:http';
import { readFile, stat, open, mkdtemp } from 'node:fs/promises';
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

// Abre o primeiro projeto da lista (o mais recente) e espera a tela dele.
async function abrirPrimeiro(pagina) {
  await pagina.locator('article.projeto').first().getByRole('button', { name: 'Abrir' }).click();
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

async function capturar(pagina, nome) {
  const caminho = join(CAPTURAS, nome);
  await pagina.screenshot({ path: caminho });
  console.log(`captura: ${caminho}`);
}

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true });
const errosGerais = [];

// 1. Guardar, recarregar, renomear, recuperar, salvar, exportar, reimportar e apagar.
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  const pagina = await contexto.newPage();
  const erros = [];
  ligarErros(pagina, erros);
  try {
    await pagina.goto(base, { waitUntil: 'load' });
    await esperarLista(pagina);
    await pagina.waitForSelector('text=Nenhum projeto guardado neste iPad', { timeout: 30_000 });
    confere(true, 'lista vazia no primeiro uso');

    await pagina.setInputFiles('input[type=file]', EXEMPLO);
    await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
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

    const campo = pagina.locator('label.rotulo-campo input.campo');
    await campo.fill('Obra Renomeada');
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
    await capturar(pagina, 'opfs-recuperacao.png').catch(() => {});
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

    // Exportar: o download do .axarq, depois reimportado como outro projeto.
    const [download] = await Promise.all([
      pagina.waitForEvent('download', { timeout: 30_000 }),
      pagina.click('.acoes-projeto button:has-text("Exportar")'),
    ]);
    // Salva com o nome sugerido (como o app Arquivos entregaria), não com o nome aleatório do download.
    const pastaTemp = await mkdtemp(join(tmpdir(), 'axiordos-export-'));
    const caminhoExportado = join(pastaTemp, download.suggestedFilename());
    await download.saveAs(caminhoExportado);
    confere(download.suggestedFilename() === 'exemplo-v22.axarq', `exportar: nome do arquivo (${download.suggestedFilename()})`);
    const cabeca = Buffer.alloc(2);
    const arquivo = await open(caminhoExportado, 'r');
    await arquivo.read(cabeca, 0, 2, 0);
    await arquivo.close();
    confere(cabeca.toString('latin1') === 'PK', 'exportar: os bytes são um ZIP (.axarq)');

    await irParaLista(pagina);
    await pagina.setInputFiles('input[type=file]', caminhoExportado);
    await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 2, null, { timeout: 30_000 });
    await abrirPrimeiro(pagina);
    resumo = await resumoDaTela(pagina);
    confere(resumo['Projeto'] === 'Obra Renomeada', `exportado e reimportado abre com o nome salvo (${resumo['Projeto']})`);
    confere(resumo['Paredes'] === '3', 'exportado e reimportado: mesmas paredes');

    // Apagar a cópia: some da lista e do OPFS.
    await irParaLista(pagina);
    const copia = pagina.locator('article.projeto').first();
    const nomeCopia = await copia.locator('h3').innerText();
    await copia.getByRole('button', { name: 'Apagar' }).click();
    await pagina.locator('.confirmar').getByRole('button', { name: 'Apagar' }).click();
    await pagina.waitForFunction(() => document.querySelectorAll('article.projeto').length === 1, null, { timeout: 20_000 });
    confere(true, `apagar: "${nomeCopia}" sai da lista`);
    const nomes = await nomesNoOpfs(pagina);
    confere(
      !nomes.some((n) => n.startsWith(`${nomeCopia}.`)),
      `apagar: nenhum arquivo de "${nomeCopia}" sobra no OPFS (${nomes.join(', ')})`,
    );
    confere(nomes.includes('exemplo-v22.axarq'), 'apagar: o outro projeto continua no OPFS');

    await capturar(pagina, 'opfs-lista.png').catch(() => {});
  } catch (erro) {
    falhas.push(`excecao no teste de guarda: ${erro.message}`);
    console.log(`FALHA excecao no teste de guarda: ${erro.message}`);
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

// 2. Duas abas com o mesmo projeto: a segunda abre só para leitura.
{
  const contexto = await navegador.newContext(OPCOES_IPAD);
  const erros = [];
  try {
    const a = await contexto.newPage();
    ligarErros(a, erros);
    await a.goto(base, { waitUntil: 'load' });
    await esperarLista(a);
    await a.setInputFiles('input[type=file]', EXEMPLO);
    await a.waitForSelector('article.projeto', { timeout: 30_000 });
    await abrirPrimeiro(a);
    await resumoDaTela(a);
    confere((await a.locator('button:has-text("Renomear")').count()) === 1, 'aba A: pode renomear (é a dona do projeto)');

    const b = await contexto.newPage();
    ligarErros(b, erros);
    await b.goto(base, { waitUntil: 'load' });
    await esperarLista(b);
    await b.waitForSelector('article.projeto', { timeout: 30_000 });
    await abrirPrimeiro(b);
    await resumoDaTela(b);
    await b.waitForSelector('.aviso:has-text("só leitura")', { timeout: 20_000 });
    confere(true, 'aba B: aviso "aberto em outra janela" (só leitura)');
    confere((await b.locator('button:has-text("Renomear")').count()) === 0, 'aba B: sem renomear');
    confere((await b.locator('button:has-text("Salvar")').count()) === 0, 'aba B: sem salvar');
    confere((await b.locator('.resumo').count()) === 1, 'aba B: o projeto aparece mesmo assim');
    await capturar(b, 'opfs-so-leitura.png').catch(() => {});
  } catch (erro) {
    falhas.push(`excecao no teste de duas abas: ${erro.message}`);
    console.log(`FALHA excecao no teste de duas abas: ${erro.message}`);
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
console.log('\nteste do armazenamento do iPad: tudo certo');
