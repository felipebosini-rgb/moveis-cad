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
const LIMITE_CORPO = 60000;
const LIMITE_LINHAS_LOG = 80;
const LIMITE_LINHA = 300;
const LIMITE_BLOCO_MINIMO = 40;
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

function ehLinhaDeFalha(linha) {
  return (
    /^test .* FAILED\s*$/.test(linha) ||
    linha.startsWith('FALHOU') ||
    linha.startsWith('error') ||
    linha.startsWith('##[error]')
  );
}

// Resume o log de um job: só as linhas que mostram a falha, sem repetir, na ordem do log.
// Sem nenhuma, as últimas 20 linhas não vazias.
function resumirLog(texto) {
  const linhas = String(texto ?? '').split('\n').map(limparLinha);
  const escolhidas = new Set();
  linhas.forEach((linha, i) => {
    if (linha.includes('minimal failing input')) {
      for (let j = i; j < linhas.length && j - i < LIMITE_BLOCO_MINIMO; j++) {
        if (j > i && linhas[j].trim() === '') break;
        escolhidas.add(linhas[j]);
      }
    }
    if (ehLinhaDeFalha(linha)) escolhidas.add(linha);
  });
  let selecionadas = [...escolhidas];
  if (selecionadas.length === 0) {
    selecionadas = linhas.filter((l) => l.trim() !== '').slice(-20);
  }
  return selecionadas
    .slice(0, LIMITE_LINHAS_LOG)
    .map((l) => cortarLinha(l))
    .join('\n')
    .replace(/```/g, "'''");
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
  const limiteDoMeio = LIMITE_CORPO - fim.length - AVISO_CORTE.length - 2;
  let corpo = cabecalho;
  let cortou = false;
  for (const secao of secoes) {
    const candidato = `${corpo}\n\n${secao}`;
    if (candidato.length > limiteDoMeio) {
      cortou = true;
      break;
    }
    corpo = candidato;
  }
  if (cortou) corpo += `\n\n${AVISO_CORTE}`;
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

// Marcas do corpo e dos comentários, na ordem em que aparecem.
function marcasDaIssue(issue, comentarios) {
  return [...marcasDe(issue.body), ...comentarios.flatMap((c) => marcasDe(c.body))];
}

async function acharIssue(api, repo, titulo) {
  const abertas = await api('GET', `/repos/${repo}/issues?state=open&labels=${ETIQUETA}&per_page=100`);
  return abertas.find((i) => !i.pull_request && i.title === titulo) ?? null;
}

async function garantirEtiqueta(api, repo) {
  try {
    await api('GET', `/repos/${repo}/labels/${ETIQUETA}`);
  } catch (erro) {
    if (erro.status !== 404) throw erro;
    await api('POST', `/repos/${repo}/labels`, { name: ETIQUETA, color: COR_ETIQUETA });
  }
}

// Um resumo por job que falhou. Log que não baixa vira `resumo: null` e o aviso sai mesmo assim.
async function coletarJobs({ run, repo, api, baixarLog }) {
  let lista;
  try {
    lista = await api('GET', `/repos/${repo}/actions/runs/${run.id}/jobs?filter=latest&per_page=100`);
  } catch {
    return null;
  }
  const falhos = (lista.jobs ?? []).filter((j) => FALHAS.has(j.conclusion));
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
    const comentarios = await api('GET', `/repos/${repo}/issues/${issue.number}/comments?per_page=100`);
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
  const comentarios = await api('GET', `/repos/${repo}/issues/${issue.number}/comments?per_page=100`);
  const marcas = marcasDaIssue(issue, comentarios);
  const ultima = marcas[marcas.length - 1];
  if (!ultima || !ultima.startsWith('rodada:')) {
    return { acao: 'nada', motivo: 'já avisado que voltou, ou sem falha registrada' };
  }
  await api('POST', `/repos/${repo}/issues/${issue.number}/comments`, { body: corpoDeVolta(run, repo) });
  return { acao: 'voltou' };
}

// `api(metodo, caminho, corpo)` devolve o JSON; `baixarLog(idDoJob)` devolve o texto do log.
async function executar({ evento, repo, api, baixarLog }) {
  const run = evento && evento.workflow_run;
  if (!run) throw new Error('evento sem workflow_run');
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

function criarApi(token) {
  return async function api(metodo, caminho, corpo) {
    const res = await fetch(`https://api.github.com${caminho}`, {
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
    const res = await fetch(`https://api.github.com/repos/${repo}/actions/jobs/${idDoJob}/logs`, {
      headers: cabecalhos(token, false),
      redirect: 'follow',
    });
    if (!res.ok) throw new Error(`log do job ${idDoJob} indisponível (status ${res.status})`);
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
