// Testes do aviso de `main` vermelha. Rodar: node --test .github/avisar-main.teste.js
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { resumirLog, corpoDaFalha, executar } = require('./avisar-main.js');

const REPO = 'o/r';
const TEXTO_FIXO_INICIO = 'Só feche com a correção mesclada';

// Trecho inventado, no formato do log do GitHub (carimbo, ANSI, crases e @ de propósito).
const LOG_SORTEADO = [
  '2026-12-24T20:00:59.3600000Z running 1 test',
  '2026-12-24T20:00:59.3632496Z test proptest_montagem::encaixa ... FAILED',
  '2026-12-24T20:00:59.3640000Z \u001b[31mFALHOU\u001b[0m encaixe fora da chapa',
  '2026-12-24T20:00:59.3650000Z minimal failing input: largura = 0',
  '2026-12-24T20:00:59.3660000Z     dados = [ 1, 2 ]',
  '',
  '2026-12-24T20:00:59.3670000Z error: falhou em ```x``` avisando @alguem',
].join('\n');

function evento({ id = 5001, nome = 'CI', conclusao = 'failure', sha = 'a1b2c3d4e5f6a7b8c9d0' } = {}) {
  return {
    workflow_run: {
      id,
      name: nome,
      html_url: `https://github.com/o/r/actions/runs/${id}`,
      head_sha: sha,
      conclusion: conclusao,
      event: 'push',
      head_branch: 'main',
    },
  };
}

const JOB_FALHO = {
  id: 9001,
  name: 'verificar (ubuntu-latest)',
  html_url: 'https://github.com/o/r/actions/runs/5001/job/9001',
  conclusion: 'failure',
  steps: [
    { name: 'Testes', conclusion: 'failure' },
    { name: 'Clippy', conclusion: 'success' },
  ],
};

function erroHttp(metodo, caminho, status) {
  const erro = new Error(`${metodo} ${caminho} falhou com status ${status}`);
  erro.status = status;
  return erro;
}

// GitHub em memória: guarda issues, comentários e etiquetas, e registra cada chamada.
function criarGitHubFalso({ jobs = [], logs = {}, issues = [], rotulos = ['main-vermelha'] } = {}) {
  const chamadas = [];
  const estado = {
    issues: issues.map((i) => ({ comments: [], state: 'open', ...i })),
    rotulos: new Set(rotulos),
    proximoNumero: 100,
  };

  async function api(metodo, caminho, corpo) {
    chamadas.push({ metodo, caminho, corpo });
    let m;
    if (metodo === 'GET' && (m = caminho.match(/^\/repos\/o\/r\/labels\/(.+)$/))) {
      if (estado.rotulos.has(m[1])) return { name: m[1] };
      throw erroHttp(metodo, caminho, 404);
    }
    if (metodo === 'POST' && caminho === '/repos/o/r/labels') {
      estado.rotulos.add(corpo.name);
      return corpo;
    }
    if (metodo === 'GET' && caminho.startsWith('/repos/o/r/issues?')) {
      const etiqueta = new URLSearchParams(caminho.split('?')[1]).get('labels');
      return estado.issues
        .filter((i) => i.state === 'open' && (i.labels ?? []).includes(etiqueta))
        .map(({ comments, ...resto }) => resto);
    }
    if (metodo === 'POST' && caminho === '/repos/o/r/issues') {
      const nova = {
        number: estado.proximoNumero++,
        title: corpo.title,
        body: corpo.body,
        labels: corpo.labels,
        state: 'open',
        comments: [],
      };
      estado.issues.push(nova);
      return nova;
    }
    if ((m = caminho.match(/^\/repos\/o\/r\/issues\/(\d+)\/comments/))) {
      const issue = estado.issues.find((i) => i.number === Number(m[1]));
      if (metodo === 'GET') return issue.comments;
      if (metodo === 'POST') {
        issue.comments.push({ body: corpo.body });
        return { body: corpo.body };
      }
    }
    if (metodo === 'GET' && caminho.startsWith('/repos/o/r/actions/runs/')) return { jobs };
    throw new Error(`rota falsa não prevista: ${metodo} ${caminho}`);
  }

  async function baixarLog(idDoJob) {
    if (!(idDoJob in logs)) throw new Error(`log do job ${idDoJob} indisponível`);
    return logs[idDoJob];
  }

  return { api, baixarLog, chamadas, estado };
}

function postsEm(gh, caminho) {
  return gh.chamadas.filter((c) => c.metodo === 'POST' && c.caminho === caminho);
}

function issuesCriadas(gh) {
  return postsEm(gh, '/repos/o/r/issues');
}

function rodar(gh, opcoes) {
  return executar({ evento: evento(opcoes), repo: REPO, api: gh.api, baixarLog: gh.baixarLog });
}

test('falha sem issue cria a issue com a etiqueta e a entrada sorteada no corpo', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  const r = await rodar(gh, {});
  assert.equal(r.acao, 'criou');
  const criacoes = issuesCriadas(gh);
  assert.equal(criacoes.length, 1);
  assert.equal(criacoes[0].corpo.title, 'main vermelha: CI');
  assert.deepEqual(criacoes[0].corpo.labels, ['main-vermelha']);
  assert.match(criacoes[0].corpo.body, /minimal failing input: largura = 0/);
  assert.match(criacoes[0].corpo.body, /<!-- rodada:5001 -->/);
});

test('segunda falha com issue aberta comenta e não cria outra issue', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  await rodar(gh, { id: 5001 });
  const r = await rodar(gh, { id: 5002 });
  assert.equal(r.acao, 'comentou');
  assert.equal(issuesCriadas(gh).length, 1);
  const comentarios = gh.estado.issues[0].comments;
  assert.equal(comentarios.length, 1);
  assert.match(comentarios[0].body, /<!-- rodada:5002 -->/);
});

test('a mesma rodada não repete na issue nem no comentário', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  await rodar(gh, { id: 5001 });
  const r = await rodar(gh, { id: 5001 });
  assert.equal(r.acao, 'ja-avisada');
  assert.equal(issuesCriadas(gh).length, 1);
  assert.equal(gh.estado.issues[0].comments.length, 0);
});

test('sucesso com issue aberta comenta uma vez, e o segundo sucesso não comenta', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  await rodar(gh, { id: 5001 });
  assert.equal((await rodar(gh, { id: 5002, conclusao: 'success' })).acao, 'voltou');
  assert.equal((await rodar(gh, { id: 5003, conclusao: 'success' })).acao, 'nada');
  const voltas = gh.estado.issues[0].comments.filter((c) => c.body.includes('<!-- voltou -->'));
  assert.equal(voltas.length, 1);
  assert.match(voltas[0].body, /Isso não fecha a pendência/);
});

test('falha, sucesso, falha, sucesso dá dois comentários de voltou', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  await rodar(gh, { id: 5001 });
  await rodar(gh, { id: 5002, conclusao: 'success' });
  await rodar(gh, { id: 5003 });
  await rodar(gh, { id: 5004, conclusao: 'success' });
  const voltas = gh.estado.issues[0].comments.filter((c) => c.body.includes('<!-- voltou -->'));
  assert.equal(voltas.length, 2);
  assert.equal(issuesCriadas(gh).length, 1);
});

test('sucesso sem issue aberta não chama POST', async () => {
  const gh = criarGitHubFalso();
  const r = await rodar(gh, { conclusao: 'success' });
  assert.equal(r.acao, 'nada');
  assert.equal(gh.chamadas.filter((c) => c.metodo === 'POST').length, 0);
});

test('cancelled avisa e diz cancelada ou tempo estourado', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  const r = await rodar(gh, { conclusao: 'cancelled' });
  assert.equal(r.acao, 'criou');
  assert.match(issuesCriadas(gh)[0].corpo.body, /cancelada ou tempo estourado/);
});

test('skipped não faz nada e não chama a API', async () => {
  const gh = criarGitHubFalso();
  const r = await rodar(gh, { conclusao: 'skipped' });
  assert.equal(r.acao, 'nada');
  assert.equal(gh.chamadas.length, 0);
});

test('workflow diferente abre outra issue', async () => {
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    issues: [{ number: 100, title: 'main vermelha: CI', labels: ['main-vermelha'], body: '' }],
  });
  await rodar(gh, { nome: 'wasm', id: 6001 });
  const criacoes = issuesCriadas(gh);
  assert.equal(criacoes.length, 1);
  assert.equal(criacoes[0].corpo.title, 'main vermelha: wasm');
});

test('log indisponível ainda avisa', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: {} });
  const r = await rodar(gh, {});
  assert.equal(r.acao, 'criou');
  assert.match(issuesCriadas(gh)[0].corpo.body, /log não disponível/);
});

test('etiqueta que não existe é criada antes da issue', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO }, rotulos: [] });
  await rodar(gh, {});
  const etiquetas = postsEm(gh, '/repos/o/r/labels');
  assert.equal(etiquetas.length, 1);
  assert.deepEqual(etiquetas[0].corpo, { name: 'main-vermelha', color: 'b60205' });
  assert.equal(issuesCriadas(gh).length, 1);
});

test('log com crases, ANSI, carimbo e @alguem sai limpo; @ fora do bloco vira @ com largura zero', () => {
  const resumo = resumirLog(LOG_SORTEADO);
  assert.match(resumo, /test proptest_montagem::encaixa \.\.\. FAILED/);
  assert.match(resumo, /FALHOU encaixe fora da chapa/);
  assert.match(resumo, /minimal failing input: largura = 0\n {4}dados = \[ 1, 2 \]/);
  assert.doesNotMatch(resumo, /\u001b/);
  assert.doesNotMatch(resumo, /2026-12-24T/);
  assert.doesNotMatch(resumo, /```/);
  assert.match(resumo, /'''x'''/);

  const corpo = corpoDaFalha({
    run: evento().workflow_run,
    repo: REPO,
    jobs: [{ nome: '@equipe-build', url: 'https://github.com/o/r/job/1', passos: ['@quem'], resumo }],
  });
  assert.match(corpo, /### @\u200Bequipe-build/);
  assert.match(corpo, /Passos que falharam: @\u200Bquem/);
  assert.doesNotMatch(corpo, /@equipe-build/);
});

test('resumirLog: nada encontrado devolve as últimas 20 linhas não vazias', () => {
  const log = Array.from({ length: 30 }, (_, i) => `linha ${i + 1}`).join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas.length, 20);
  assert.equal(linhas[0], 'linha 11');
  assert.equal(linhas[19], 'linha 30');
});

test('resumirLog: o bloco minimal failing input para em 40 linhas', () => {
  const log = ['minimal failing input: x = 1', ...Array.from({ length: 50 }, (_, i) => `v${i}`)].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas.length, 40);
});

test('resumirLog: no máximo 80 linhas e 300 caracteres por linha, com reticências', () => {
  const log = Array.from({ length: 100 }, (_, i) => `error ${i} ${'x'.repeat(400)}`).join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas.length, 80);
  assert.equal(linhas[0].length, 300);
  assert.ok(linhas[0].endsWith('…'));
});

test('corpo gigante fica abaixo de 60.000 caracteres, com a marca e o texto fixo', () => {
  const resumo = Array.from({ length: 80 }, () => 'l'.repeat(299)).join('\n');
  const jobs = Array.from({ length: 300 }, (_, i) => ({
    nome: `job ${i}`,
    url: `https://github.com/o/r/job/${i}`,
    passos: ['passo'],
    resumo,
  }));
  const corpo = corpoDaFalha({ run: evento().workflow_run, repo: REPO, jobs });
  assert.ok(corpo.length < 60000, `tamanho ${corpo.length}`);
  assert.ok(corpo.includes(TEXTO_FIXO_INICIO));
  assert.ok(corpo.includes('<!-- rodada:5001 -->'));
  assert.ok(corpo.includes('Resumos cortados'));
});

test('PR com o mesmo título na lista não é confundido com issue', async () => {
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    issues: [
      {
        number: 7,
        title: 'main vermelha: CI',
        labels: ['main-vermelha'],
        body: '<!-- rodada:4000 -->',
        pull_request: { url: 'https://api.github.com/repos/o/r/pulls/7' },
      },
    ],
  });
  const r = await rodar(gh, {});
  assert.equal(r.acao, 'criou');
  assert.equal(issuesCriadas(gh).length, 1);
  assert.equal(gh.estado.issues[0].comments.length, 0);
});

test('token não aparece em mensagem de erro do script', () => {
  const token = 'token-de-teste-nao-vazar-123';
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'avisar-main-'));
  const arquivoEvento = path.join(dir, 'evento.json');
  fs.writeFileSync(arquivoEvento, JSON.stringify(evento()));
  // Simula a API respondendo 500 para qualquer chamada.
  const trecho = "globalThis.fetch = async () => new Response('{}', { status: 500 });";
  const resultado = spawnSync(
    process.execPath,
    ['--import', `data:text/javascript,${encodeURIComponent(trecho)}`, path.join(__dirname, 'avisar-main.js')],
    {
      env: {
        PATH: process.env.PATH,
        GITHUB_TOKEN: token,
        GITHUB_REPOSITORY: REPO,
        GITHUB_EVENT_PATH: arquivoEvento,
      },
      encoding: 'utf8',
    },
  );
  fs.rmSync(dir, { recursive: true, force: true });
  assert.equal(resultado.status, 1);
  assert.match(resultado.stderr, /status 500/);
  assert.ok(!resultado.stderr.includes(token));
  assert.ok(!resultado.stdout.includes(token));
});
