// Aviso automático de `main` vermelha.
//
// Quando um workflow da `main` termina em falha, abre a issue `main vermelha: <nome do workflow>`
// (ou comenta nela, se já estiver aberta) com o que quebrou. Quando a rodada seguinte passa, comenta
// que passou de novo, sem fechar a issue: a pendência só se fecha com a correção mesclada ou com a
// causa escrita na própria issue.
//
// Roda pelo workflow `.github/workflows/avisar-main.yml`, disparado por `workflow_run`. Se a CI nem
// começar (por exemplo, sem minutos no GitHub), este aviso também não roda.
//
// Só usa módulos nativos e `fetch`. O evento é lido do arquivo em GITHUB_EVENT_PATH: nenhum texto
// do evento entra em comando de shell.

const fs = require('node:fs');

const ETIQUETA = 'main-vermelha';
const COR_ETIQUETA = 'b60205';
const USUARIO_DO_AVISO = 'github-actions[bot]';
const LIMITE_CORPO = 60000;
const LIMITE_LINHAS_LOG = 80;
const LIMITE_LINHA = 300;
const LIMITE_BLOCO_TESTE = 20; // linhas de um `not ok` do TAP, sem o ... que o encerra
const LIMITE_ANTES_DO_ERRO = 40; // linhas não vazias antes do primeiro ##[error], quando o passo só tem ele
const LIMITE_ENTRADA = 150; // linhas da entrada sorteada, fora das 80 do resumo
const AVISO_ENTRADA = '… entrada cortada, veja o log';
const LIMITE_BLOCO_PANICO = 7; // a linha do `panicked at` e até 6 seguintes
const POR_PAGINA = 100;
const ESPERAS_PADRAO = [1000, 3000]; // ms entre as tentativas: 3 no total
const FALHAS = new Set(['failure', 'timed_out', 'cancelled', 'startup_failure']);
const SUCESSOS = new Set(['success']);
const TEXTO_FIXO =
  'Só feche com a correção mesclada ou com a causa escrita aqui. Se o teste sorteia dados e a rodada seguinte passou, o defeito continua: guarde a entrada acima num teste fixo. Antes de corrigir, comente aqui que está cuidando, para duas threads não fazerem o mesmo.';
const AVISO_CORTE = '_Resumos cortados: o corpo passou de 60.000 caracteres._';
const MARCA_VOLTOU = '<!-- voltou -->';

const ANSI = /\x1b\[[0-9;?]*[A-Za-z]/g;
const CARIMBO = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z /;
const MARCA = /<!-- (rodada:\d+|voltou) -->/g;

// Texto vindo de fora (nome de job, de passo, título, link): sem quebra de linha e sem notificar ninguém.
// Também desfaz `<!--`, para um texto de fora não parecer uma marca do aviso.
function neutralizar(texto) {
  return String(texto ?? '')
    .replace(/\r\n|\r|\n/g, ' ')
    .replace(/@/g, '@\u200B')
    .replace(/<!--/g, '<!- -');
}

function cortarLinha(texto, max = LIMITE_LINHA) {
  return texto.length > max ? `${texto.slice(0, max - 1)}…` : texto;
}

function limparLinha(linha) {
  return linha.replace(/\r/g, '').replace(ANSI, '').replace(CARIMBO, '');
}

// Trechos copiados inteiros, com as linhas repetidas. `tipo` diz a prioridade no limite de linhas.
const BLOCOS = [
  {
    tipo: 'minimo',
    inicio: (l) => l.includes('minimal failing input'),
    max: LIMITE_ENTRADA,
    para: (l) => l.trim() === '',
  },
  {
    // Falha de teste no TAP (node --test sem terminal): o `not ok` e o YAML até a linha `...`, incluída.
    // `# SKIP` e `# TODO` na linha não são falha.
    tipo: 'teste',
    inicio: (l) => /^\s*not ok \d+ /.test(l) && !/#\s*(skip|todo)\b/i.test(l),
    max: LIMITE_BLOCO_TESTE,
    para: (l) => l.trim() === '...',
    incluiParada: true,
  },
  {
    tipo: 'panico',
    inicio: (l) => l.includes('panicked at'),
    max: LIMITE_BLOCO_PANICO,
    // O proptest escreve `minimal failing input` logo depois do panic: esse trecho é de outro bloco.
    para: (l) =>
      l.trim() === '' ||
      l.startsWith('stack backtrace:') ||
      l.startsWith('note: ') ||
      l.includes('minimal failing input') ||
      l.includes('panicked at'),
  },
];

// Devolve o trecho e se ele foi cortado no limite (há mais conteúdo do bloco depois dele).
function lerBloco(linhas, i, bloco) {
  const trecho = [linhas[i]];
  let j = i + 1;
  for (; j < linhas.length && trecho.length < bloco.max; j++) {
    if (bloco.para(linhas[j])) {
      if (bloco.incluiParada) trecho.push(linhas[j]);
      break;
    }
    trecho.push(linhas[j]);
  }
  const cortado = trecho.length === bloco.max && j < linhas.length && !bloco.para(linhas[j]);
  return { linhas: trecho, cortado };
}

// Prioridade no limite de 80 linhas: 1) minimal failing input inteiro; 2) linhas `test ... FAILED` e
// `FALHOU`; 3) os 3 últimos blocos de pânico; 4) linhas de erro. A saída segue a ordem do log.
const PANICOS_NO_RESUMO = 3;

function classificarLinha(linha) {
  if (/^test .* FAILED\s*$/.test(linha) || linha.startsWith('FALHOU')) return 'teste';
  if (linha.trimStart().startsWith('✖ ')) return 'teste';
  if (linha.startsWith('error') || linha.startsWith('##[error]')) return 'erro';
  return null;
}

function resumirLog(texto) {
  const linhas = String(texto ?? '').split('\n').map(limparLinha);
  const entradas = [];
  const blocosVistos = new Set();
  const linhasVistas = new Set();
  let i = 0;
  while (i < linhas.length) {
    const bloco = BLOCOS.find((b) => b.inicio(linhas[i]));
    if (bloco) {
      const { linhas: trecho, cortado } = lerBloco(linhas, i, bloco);
      const chave = trecho.join('\n');
      if (!blocosVistos.has(chave)) {
        blocosVistos.add(chave);
        entradas.push({ tipo: bloco.tipo, linhas: trecho, cortado });
      }
      i += trecho.length;
      continue;
    }
    const tipo = classificarLinha(linhas[i]);
    if (tipo && !linhasVistas.has(linhas[i])) {
      linhasVistas.add(linhas[i]);
      entradas.push({ tipo, linhas: [linhas[i]] });
    }
    i++;
  }

  // Passo que só terminou com o erro genérico do GitHub (`##[error]Process completed...`), sem nenhuma
  // outra linha de falha: sai o fim do que veio antes do primeiro ##[error], e as linhas ##[error].
  // A limpeza do job, depois delas, fica de fora.
  const soFimDoPasso =
    entradas.length > 0 && entradas.every((e) => e.tipo === 'erro' && e.linhas[0].startsWith('##[error]'));
  if (soFimDoPasso) {
    const primeiro = linhas.findIndex((l) => l.startsWith('##[error]'));
    const antes = linhas
      .slice(0, primeiro)
      .filter((l) => l.trim() !== '')
      .slice(-LIMITE_ANTES_DO_ERRO);
    const erros = entradas.map((e) => e.linhas[0]);
    return [...antes, ...erros]
      .slice(0, LIMITE_LINHAS_LOG)
      .map((l) => cortarLinha(l))
      .join('\n')
      .replace(/```/g, "'''");
  }

  if (entradas.length === 0) {
    return linhas
      .filter((l) => l.trim() !== '')
      .slice(-20)
      .map((l) => cortarLinha(l))
      .join('\n')
      .replace(/```/g, "'''");
  }

  // A entrada tem orçamento próprio (150 linhas). Os outros tipos dividem as 80 linhas, por prioridade.
  const aceitos = new Map(); // entrada -> linhas que entram
  const comAviso = new Set(); // entradas de minimal failing input que foram cortadas
  let restanteEntrada = LIMITE_ENTRADA;
  for (const e of entradas.filter((x) => x.tipo === 'minimo')) {
    const corte = e.linhas.slice(0, restanteEntrada);
    aceitos.set(e, corte);
    restanteEntrada -= corte.length;
    if (e.cortado || corte.length < e.linhas.length) comAviso.add(e);
  }

  const panicos = entradas.filter((e) => e.tipo === 'panico');
  const panicosEscolhidos = new Set(panicos.slice(-PANICOS_NO_RESUMO));
  let restante = LIMITE_LINHAS_LOG;
  for (const tipo of ['teste', 'panico', 'erro']) {
    for (const e of entradas) {
      if (e.tipo !== tipo || restante === 0) continue;
      if (tipo === 'panico' && !panicosEscolhidos.has(e)) continue;
      const corte = e.linhas.slice(0, restante);
      aceitos.set(e, corte);
      restante -= corte.length;
    }
  }

  const saida = [];
  let avisoFeito = false;
  for (const e of entradas) {
    if (aceitos.has(e)) saida.push(...aceitos.get(e));
    if (comAviso.has(e) && !avisoFeito) {
      saida.push(AVISO_ENTRADA);
      avisoFeito = true;
    }
  }
  return saida.map((l) => cortarLinha(l)).join('\n').replace(/```/g, "'''");
}

function conclusaoTexto(conclusao) {
  return conclusao === 'cancelled' ? 'cancelled (cancelada ou tempo estourado)' : conclusao;
}

function sha7(run) {
  return String(run.head_sha ?? '').slice(0, 7);
}

function linkDoCommit(repo, run) {
  return `[${sha7(run)}](https://github.com/${repo}/commit/${run.head_sha})`;
}

function tituloDe(run) {
  return `main vermelha: ${neutralizar(cortarLinha(run.name ?? 'sem nome'))}`;
}

function secaoDoJob(job) {
  const passos = job.passos.length
    ? job.passos.map((p) => neutralizar(cortarLinha(p))).join(', ')
    : 'nenhum passo marcado (veja o link)';
  const linhas = [
    `### ${neutralizar(cortarLinha(job.nome))}`,
    `Link: ${neutralizar(job.url)}`,
    `Passos que falharam: ${passos}`,
  ];
  if (job.resumo === null) {
    linhas.push('Resumo do log: log não disponível');
  } else {
    // Dentro do bloco de código, `<!--` some do texto: a marca do aviso só pode vir do próprio aviso.
    const resumo = job.resumo.replace(/<!--/g, '<!- -') || '(nenhuma linha útil no log)';
    linhas.push('Resumo do log:', '```', resumo, '```');
  }
  return linhas.join('\n');
}

// Corpo da issue e do comentário de falha. `jobs` é a lista dos jobs que falharam, cada um com
// { nome, url, passos, resumo }; `resumo` é null quando o log não pôde ser baixado; `jobs` é null
// quando a lista de jobs não pôde ser lida.
function corpoDaFalha({ run, repo, jobs }) {
  const marca = `<!-- rodada:${run.id} -->`;
  const cabecalho = [
    `Rodada: ${neutralizar(run.html_url)}`,
    `Commit: ${linkDoCommit(repo, run)}`,
    `Conclusão: ${conclusaoTexto(run.conclusion)}`,
  ].join('\n');

  let secoes;
  if (jobs === null) {
    secoes = ['_Lista de jobs não disponível. Veja a rodada pelo link._'];
  } else if (jobs.length === 0) {
    secoes = ['_Nenhum job com falha na lista. Veja a rodada pelo link._'];
  } else {
    secoes = jobs.map(secaoDoJob);
  }

  const fim = `\n\n${TEXTO_FIXO}\n\n${marca}`;
  const limiteDoMeio = LIMITE_CORPO - fim.length - AVISO_CORTE.length - AVISO_ENTRADA.length - 4;
  let corpo = cabecalho;
  let indiceDeCorte = -1;
  for (let k = 0; k < secoes.length; k++) {
    const candidato = `${corpo}\n\n${secoes[k]}`;
    if (candidato.length > limiteDoMeio) {
      indiceDeCorte = k;
      break;
    }
    corpo = candidato;
  }
  if (indiceDeCorte >= 0) {
    corpo += `\n\n${AVISO_CORTE}`;
    // Se o corte tirou a entrada sorteada, o aviso da entrada vai junto.
    if (secoes.slice(indiceDeCorte).some((sec) => sec.includes('minimal failing input'))) {
      corpo += `\n${AVISO_ENTRADA}`;
    }
  }
  return `${corpo}${fim}\n`;
}

function corpoDeVolta(run, repo) {
  return [
    `Passou de novo no commit ${linkDoCommit(repo, run)} (rodada ${neutralizar(run.html_url)}).`,
    'Isso não fecha a pendência: só a correção mesclada ou a causa escrita nesta issue fecham.',
    '',
    MARCA_VOLTOU,
  ].join('\n');
}

function marcasDe(texto) {
  return [...String(texto ?? '').matchAll(MARCA)].map((m) => m[1]);
}

// Só conta marca escrita pelo aviso (github-actions[bot]): visitante que cola uma marca não muda nada.
function escritoPeloAviso(item) {
  return item?.user?.login === USUARIO_DO_AVISO;
}

// Marcas do corpo e dos comentários, na ordem em que aparecem.
function marcasDaIssue(issue, comentarios) {
  return [
    ...(escritoPeloAviso(issue) ? marcasDe(issue.body) : []),
    ...comentarios.filter(escritoPeloAviso).flatMap((c) => marcasDe(c.body)),
  ];
}

// Lê todas as páginas (100 por página) até vir uma página com menos de 100 itens.
async function paginar(api, caminho, extrair = (r) => r) {
  const sep = caminho.includes('?') ? '&' : '?';
  const todos = [];
  for (let num = 1; ; num++) {
    const itens = extrair(await api('GET', `${caminho}${sep}per_page=${POR_PAGINA}&page=${num}`));
    todos.push(...itens);
    if (itens.length < POR_PAGINA) return todos;
  }
}

async function acharIssue(api, repo, titulo) {
  const abertas = await paginar(api, `/repos/${repo}/issues?state=open&labels=${ETIQUETA}`);
  return abertas.find((i) => !i.pull_request && i.title === titulo) ?? null;
}

async function listarComentarios(api, repo, issue) {
  return paginar(api, `/repos/${repo}/issues/${issue.number}/comments`);
}

// Criar a etiqueta é só para a issue ter onde ficar. 422 é outra rodada que criou junto: segue.
async function garantirEtiqueta(api, repo) {
  try {
    await api('GET', `/repos/${repo}/labels/${ETIQUETA}`);
  } catch (erro) {
    if (erro.status !== 404) throw erro;
    try {
      await api('POST', `/repos/${repo}/labels`, { name: ETIQUETA, color: COR_ETIQUETA });
    } catch (erroCriacao) {
      if (erroCriacao.status !== 422) throw erroCriacao;
    }
  }
}

// Um resumo por job que falhou. Log que não baixa vira `resumo: null` e o aviso sai mesmo assim.
async function coletarJobs({ run, repo, api, baixarLog }) {
  let lista;
  try {
    lista = await paginar(api, `/repos/${repo}/actions/runs/${run.id}/jobs?filter=latest`, (r) => r.jobs ?? []);
  } catch {
    return null;
  }
  const falhos = lista.filter((j) => FALHAS.has(j.conclusion));
  const jobs = [];
  for (const job of falhos) {
    let resumo = null;
    try {
      resumo = resumirLog(await baixarLog(job.id));
    } catch {
      resumo = null;
    }
    jobs.push({
      nome: job.name,
      url: job.html_url,
      passos: (job.steps ?? []).filter((s) => FALHAS.has(s.conclusion)).map((s) => s.name),
      resumo,
    });
  }
  return jobs;
}

async function avisarFalha({ run, repo, api, baixarLog }) {
  const titulo = tituloDe(run);
  const issue = await acharIssue(api, repo, titulo);
  if (issue) {
    const comentarios = await listarComentarios(api, repo, issue);
    if (marcasDaIssue(issue, comentarios).includes(`rodada:${run.id}`)) {
      return { acao: 'ja-avisada', motivo: 'esta rodada já está na issue' };
    }
    const jobs = await coletarJobs({ run, repo, api, baixarLog });
    await api('POST', `/repos/${repo}/issues/${issue.number}/comments`, {
      body: corpoDaFalha({ run, repo, jobs }),
    });
    return { acao: 'comentou' };
  }
  await garantirEtiqueta(api, repo);
  const jobs = await coletarJobs({ run, repo, api, baixarLog });
  await api('POST', `/repos/${repo}/issues`, {
    title: titulo,
    body: corpoDaFalha({ run, repo, jobs }),
    labels: [ETIQUETA],
  });
  return { acao: 'criou' };
}

async function avisarSucesso({ run, repo, api }) {
  const issue = await acharIssue(api, repo, tituloDe(run));
  if (!issue) return { acao: 'nada', motivo: 'sem issue aberta' };
  const comentarios = await listarComentarios(api, repo, issue);
  const marcas = marcasDaIssue(issue, comentarios);
  const ultima = marcas[marcas.length - 1];
  if (!ultima || !ultima.startsWith('rodada:')) {
    return { acao: 'nada', motivo: 'já avisado que voltou, ou sem falha registrada' };
  }
  const idDaFalha = Number(ultima.slice('rodada:'.length));
  if (run.id < idDaFalha) {
    return { acao: 'nada', motivo: 'rodada mais antiga que a última falha' };
  }
  await api('POST', `/repos/${repo}/issues/${issue.number}/comments`, { body: corpoDeVolta(run, repo) });
  return { acao: 'voltou' };
}

const dormir = (ms) => new Promise((resolver) => setTimeout(resolver, ms));

// Repete a chamada em 429, 5xx ou erro de rede (`erro.rede`), com as esperas dadas; 3 tentativas no total.
function comTentativas(fn, { esperar, esperas }) {
  return async (...args) => {
    for (let tentativa = 0; ; tentativa++) {
      try {
        return await fn(...args);
      } catch (erro) {
        const repetivel = erro.rede === true || erro.status === 429 || erro.status >= 500;
        if (!repetivel || tentativa >= esperas.length) throw erro;
        await esperar(esperas[tentativa]);
      }
    }
  };
}

// `api(metodo, caminho, corpo)` devolve o JSON; `baixarLog(idDoJob)` devolve o texto do log.
// `esperar` e `esperas` (ms entre as tentativas) existem para o teste não esperar de verdade.
async function executar({
  evento,
  repo,
  api: apiBruta,
  baixarLog: baixarLogBruto,
  esperar = dormir,
  esperas = ESPERAS_PADRAO,
}) {
  const run = evento && evento.workflow_run;
  if (!run) throw new Error('evento sem workflow_run');
  const opcoes = { esperar, esperas };
  const api = comTentativas(apiBruta, opcoes);
  const baixarLog = comTentativas(baixarLogBruto, opcoes);
  if (SUCESSOS.has(run.conclusion)) return avisarSucesso({ run, repo, api });
  if (FALHAS.has(run.conclusion)) return avisarFalha({ run, repo, api, baixarLog });
  return { acao: 'nada', motivo: `conclusão ${run.conclusion} não avisa` };
}

function cabecalhos(token, comCorpo) {
  const h = {
    Authorization: `Bearer ${token}`,
    Accept: 'application/vnd.github+json',
    'X-GitHub-Api-Version': '2022-11-28',
    'User-Agent': 'avisar-main',
  };
  if (comCorpo) h['Content-Type'] = 'application/json';
  return h;
}

// Falha de rede vira erro marcado com `rede: true`, para a repetição; a mensagem não leva o token.
async function pedir(url, opcoes) {
  try {
    return await fetch(url, opcoes);
  } catch (erro) {
    erro.rede = true;
    throw erro;
  }
}

function criarApi(token) {
  return async function api(metodo, caminho, corpo) {
    const res = await pedir(`https://api.github.com${caminho}`, {
      method: metodo,
      headers: cabecalhos(token, corpo !== undefined),
      body: corpo === undefined ? undefined : JSON.stringify(corpo),
    });
    if (!res.ok) {
      const erro = new Error(`${metodo} ${caminho} falhou com status ${res.status}`);
      erro.status = res.status;
      throw erro;
    }
    if (res.status === 204) return null;
    return res.json();
  };
}

function criarBaixarLog(token, repo) {
  return async function baixarLog(idDoJob) {
    const res = await pedir(`https://api.github.com/repos/${repo}/actions/jobs/${idDoJob}/logs`, {
      headers: cabecalhos(token, false),
      redirect: 'follow',
    });
    if (!res.ok) {
      const erro = new Error(`log do job ${idDoJob} indisponível (status ${res.status})`);
      erro.status = res.status;
      throw erro;
    }
    return res.text();
  };
}

async function principal() {
  const token = process.env.GITHUB_TOKEN;
  const repo = process.env.GITHUB_REPOSITORY;
  const arquivoEvento = process.env.GITHUB_EVENT_PATH;
  if (!token || !repo || !arquivoEvento) {
    throw new Error('faltam GITHUB_TOKEN, GITHUB_REPOSITORY ou GITHUB_EVENT_PATH');
  }
  const evento = JSON.parse(fs.readFileSync(arquivoEvento, 'utf8'));
  const resultado = await executar({
    evento,
    repo,
    api: criarApi(token),
    baixarLog: criarBaixarLog(token, repo),
  });
  const motivo = resultado.motivo ? ` (${resultado.motivo})` : '';
  console.log(`avisar-main: ${resultado.acao}${motivo}`);
}

module.exports = { resumirLog, corpoDaFalha, executar };

if (require.main === module) {
  principal().catch((erro) => {
    console.error(`avisar-main: ${erro.message}`);
    process.exitCode = 1;
  });
}
