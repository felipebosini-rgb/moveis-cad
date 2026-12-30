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
const BOT = { login: 'github-actions[bot]' };
const VISITANTE = { login: 'visitante' };
const SEM_ESPERA = async () => {};
const AVISO_ENTRADA = '… entrada cortada, veja o log';

// Trecho inventado, no formato do log do GitHub (carimbo, ANSI, crases e @ de propósito).
const LOG_SORTEADO = [
  '2026-12-24T20:00:59.3600000Z running 1 test',
  '2026-12-24T20:00:59.3632496Z test proptest_montagem::encaixa ... FAILED',
  '2026-12-24T20:00:59.3640000Z \u001b[31mFALHOU\u001b[0m encaixe fora do limite',
  '2026-12-24T20:00:59.3650000Z minimal failing input: largura = 0',
  '2026-12-24T20:00:59.3660000Z     dados = [ 1, 2 ]',
  '',
  '2026-12-24T20:00:59.3670000Z error: falhou em ```x``` avisando @alguem',
].join('\n');

const PANICO_RUST = [
  "thread 'main' panicked at src/lib.rs:5:5:",
  'assertion `left == right` failed',
  '  left: 1',
  ' right: 2',
  'note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace',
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

function pagina(itens, query) {
  const por = Number(query.get('per_page') ?? 30);
  const num = Number(query.get('page') ?? 1);
  return itens.slice((num - 1) * por, num * por);
}

// GitHub em memória: guarda issues, comentários e etiquetas, e registra cada chamada.
// `falhar` manda erros em ordem, por chave "METODO /caminho": número é status HTTP; 'rede' é falha de rede.
function criarGitHubFalso({ jobs = [], logs = {}, issues = [], rotulos = ['main-vermelha'], falhar = {} } = {}) {
  const chamadas = [];
  const filas = Object.fromEntries(Object.entries(falhar).map(([k, v]) => [k, [...v]]));
  const estado = {
    issues: issues.map((i) => ({
      state: 'open',
      user: BOT,
      ...i,
      comments: (i.comments ?? []).map((c) => ({ user: BOT, ...c })),
    })),
    rotulos: new Set(rotulos),
    proximoNumero: 100,
  };

  async function api(metodo, caminhoCompleto, corpo) {
    chamadas.push({ metodo, caminho: caminhoCompleto, corpo });
    const [caminho, qs] = caminhoCompleto.split('?');
    const query = new URLSearchParams(qs ?? '');
    const fila = filas[`${metodo} ${caminho}`];
    if (fila && fila.length) {
      const falha = fila.shift();
      if (falha === 'rede') {
        const erro = new Error('fetch failed');
        erro.rede = true;
        throw erro;
      }
      throw erroHttp(metodo, caminho, falha);
    }
    let m;
    if (metodo === 'GET' && (m = caminho.match(/^\/repos\/o\/r\/labels\/(.+)$/))) {
      if (estado.rotulos.has(m[1])) return { name: m[1] };
      throw erroHttp(metodo, caminho, 404);
    }
    if (metodo === 'POST' && caminho === '/repos/o/r/labels') {
      estado.rotulos.add(corpo.name);
      return corpo;
    }
    if (metodo === 'GET' && caminho === '/repos/o/r/issues') {
      const etiqueta = query.get('labels');
      const abertas = estado.issues
        .filter((i) => i.state === 'open' && (i.labels ?? []).includes(etiqueta))
        .map(({ comments, ...resto }) => resto);
      return pagina(abertas, query);
    }
    if (metodo === 'POST' && caminho === '/repos/o/r/issues') {
      const nova = {
        number: estado.proximoNumero++,
        title: corpo.title,
        body: corpo.body,
        labels: corpo.labels,
        state: 'open',
        user: BOT,
        comments: [],
      };
      estado.issues.push(nova);
      return nova;
    }
    if ((m = caminho.match(/^\/repos\/o\/r\/issues\/(\d+)\/comments$/))) {
      const issue = estado.issues.find((i) => i.number === Number(m[1]));
      if (metodo === 'GET') return pagina(issue.comments, query);
      if (metodo === 'POST') {
        issue.comments.push({ body: corpo.body, user: BOT });
        return { body: corpo.body };
      }
    }
    if (metodo === 'GET' && caminho.startsWith('/repos/o/r/actions/runs/')) {
      return { jobs: pagina(jobs, query) };
    }
    throw new Error(`rota falsa não prevista: ${metodo} ${caminhoCompleto}`);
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

function rodar(gh, opcoes = {}, extra = {}) {
  return executar({
    evento: evento(opcoes),
    repo: REPO,
    api: gh.api,
    baixarLog: gh.baixarLog,
    esperar: SEM_ESPERA,
    ...extra,
  });
}

function marcasVoltou(issue) {
  return issue.comments.filter((c) => c.body.includes('<!-- voltou -->'));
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
  const voltas = marcasVoltou(gh.estado.issues[0]);
  assert.equal(voltas.length, 1);
  assert.match(voltas[0].body, /Isso não fecha a pendência/);
});

test('falha, sucesso, falha, sucesso dá dois comentários de voltou', async () => {
  const gh = criarGitHubFalso({ jobs: [JOB_FALHO], logs: { 9001: LOG_SORTEADO } });
  await rodar(gh, { id: 5001 });
  await rodar(gh, { id: 5002, conclusao: 'success' });
  await rodar(gh, { id: 5003 });
  await rodar(gh, { id: 5004, conclusao: 'success' });
  assert.equal(marcasVoltou(gh.estado.issues[0]).length, 2);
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

test('etiqueta criada por outra rodada (POST responde 422) não impede o aviso', async () => {
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    rotulos: [],
    falhar: { 'POST /repos/o/r/labels': [422] },
  });
  const r = await rodar(gh, {});
  assert.equal(r.acao, 'criou');
  assert.equal(issuesCriadas(gh).length, 1);
});

test('log com crases, ANSI, carimbo e @alguem sai limpo; @ fora do bloco vira @ com largura zero', () => {
  const resumo = resumirLog(LOG_SORTEADO);
  assert.match(resumo, /test proptest_montagem::encaixa \.\.\. FAILED/);
  assert.match(resumo, /FALHOU encaixe fora do limite/);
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

test('resumirLog: o bloco minimal failing input para em 150 linhas, com aviso de corte', () => {
  const log = ['minimal failing input: x = 1', ...Array.from({ length: 200 }, (_, i) => `v${i}`)].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas.length, 151);
  assert.equal(linhas[149], 'v148');
  assert.equal(linhas[150], AVISO_ENTRADA);
});


test('resumirLog: no máximo 80 linhas e 300 caracteres por linha, com reticências', () => {
  const log = Array.from({ length: 100 }, (_, i) => `error ${i} ${'x'.repeat(400)}`).join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas.length, 80);
  assert.equal(linhas[0].length, 300);
  assert.ok(linhas[0].endsWith('…'));
});

test('resumirLog: o bloco minimal failing input copia as linhas repetidas, na ordem', () => {
  const log = [
    'minimal failing input: x = 0',
    '    x: 0.0,',
    '    x: 0.0,',
    '    y: 1',
    '',
    'error depois do bloco',
  ].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas.filter((l) => l === '    x: 0.0,').length, 2);
  assert.deepEqual(linhas.slice(0, 4), [
    'minimal failing input: x = 0',
    '    x: 0.0,',
    '    x: 0.0,',
    '    y: 1',
  ]);
  assert.equal(linhas[4], 'error depois do bloco');
});

test('resumirLog: o mesmo bloco repetido no log aparece uma vez só', () => {
  const bloco = ['minimal failing input: z = 3', '    k: 2', ''];
  const log = [...bloco, 'error primeiro', ...bloco].join('\n');
  const resumo = resumirLog(log);
  assert.equal(resumo.split('minimal failing input').length - 1, 1);
});

test('resumirLog: o bloco não perde lugar para outras linhas no limite de 80', () => {
  const erros = Array.from({ length: 100 }, (_, i) => `error ${i}`);
  const log = [...erros, 'minimal failing input: y = 2', '    dados = 3', ''].join('\n');
  const linhas = resumirLog(log).split('\n');
  // A entrada tem orçamento próprio, fora das 80 linhas do resumo: 80 erros mais o bloco inteiro.
  assert.equal(linhas.length, 82);
  const inicio = linhas.indexOf('minimal failing input: y = 2');
  assert.equal(inicio, 80);
  assert.equal(linhas[inicio + 1], '    dados = 3');
});

test('resumirLog: linha de panicked at com as 6 seguintes, com left e right', () => {
  const linhas = resumirLog(PANICO_RUST).split('\n');
  assert.equal(linhas[0], "thread 'main' panicked at src/lib.rs:5:5:");
  assert.ok(linhas.includes('  left: 1'));
  assert.ok(linhas.includes(' right: 2'));
  assert.ok(!linhas.some((l) => l.startsWith('note:')));
});

test('resumirLog: o trecho do panic para em stack backtrace e em no máximo 6 linhas seguintes', () => {
  const comBacktrace = [
    "thread 'main' panicked at src/lib.rs:9:1:",
    'falhou',
    'stack backtrace:',
    '   0: algo',
  ].join('\n');
  assert.ok(!resumirLog(comBacktrace).includes('stack backtrace:'));
  const comMuitas = [
    "thread 'main' panicked at src/lib.rs:9:1:",
    ...Array.from({ length: 10 }, (_, i) => `extra ${i}`),
  ].join('\n');
  assert.equal(resumirLog(comMuitas).split('\n').length, 7);
});

// Forma do panic do proptest, como no log real: linha do panicked at, Test failed, left e right.
function panicoProptest(n) {
  return [
    `thread 'caso_${n}' (${6000 + n}) panicked at tests/caso.rs:${100 + n}:1:`,
    `Test failed: assertion failed: caso ${n}`,
    `  left: \`["IN00${n}"]\`,`,
    ` right: \`["ERR002"]\`: detalhe ${n}`,
  ];
}

test('resumirLog: o trecho do panic para antes de minimal failing input', () => {
  const bloco = ['minimal failing input: itens = [', ...Array.from({ length: 9 }, (_, k) => `    Item { x: ${k} mm },`), ']'];
  const log = [...panicoProptest(1), ...bloco].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.deepEqual(linhas.slice(0, 4), panicoProptest(1));
  assert.deepEqual(linhas.slice(4), bloco);
});

test('resumirLog: 30 pânicos antes da entrada não a escondem, e a entrada de 6 pontos sai inteira', () => {
  const pontos = Array.from({ length: 6 }, (_, k) => `    Ponto { x: ${k + 1} mm, y: ${k + 1} mm },`);
  const log = [
    ...Array.from({ length: 30 }, (_, n) => panicoProptest(n)).flat(),
    'minimal failing input: pontos = [',
    ...pontos,
    ']',
    '',
  ].join('\n');
  const linhas = resumirLog(log).split('\n');
  const inicio = linhas.indexOf('minimal failing input: pontos = [');
  assert.notEqual(inicio, -1);
  assert.deepEqual(linhas.slice(inicio + 1, inicio + 8), [...pontos, ']']);
  const panicos = linhas.filter((l) => l.includes('panicked at'));
  assert.ok(panicos.length <= 3, `panicos na saída: ${panicos.length}`);
});

test('resumirLog: formato real completo, com test FAILED, panic, minimal de 30 linhas, error e ##[error]', () => {
  const bloco = [
    'minimal failing input: itens = [',
    '    [',
    ...Array.from({ length: 26 }, (_, k) => `        Item { x: ${k} mm, y: 1 mm },`),
    '    ],',
    ']',
  ];
  const log = [
    '2026-12-24T20:00:59.1125198Z test caso_exemplo_aceito ... FAILED',
    "2026-12-24T20:00:59.3627840Z thread 'caso_exemplo_aceito' (62192) panicked at tests/caso.rs:607:1:",
    '2026-12-24T20:00:59.3628246Z Test failed: assertion failed: `(left == right)` ',
    '2026-12-24T20:00:59.3628475Z   left: `["ERR001"]`, ',
    '2026-12-24T20:00:59.3630507Z  right: `["ERR002"]`: [Diagnostico { codigo: "ERR001" }]',
    ...bloco.map((l) => `2026-12-24T20:00:59.3632496Z ${l}`),
    '',
    '2026-12-24T20:00:59.3650000Z stack backtrace:',
    '   0: __rustc::rust_begin_unwind',
    'note: Some details are omitted, run with `RUST_BACKTRACE=full` for a verbose backtrace.',
    '',
    '2026-12-24T20:00:59.3650212Z test result: FAILED. 18 passed; 1 failed; 0 ignored',
    '\u001b[1m\u001b[91merror\u001b[0m: test failed, to rerun pass `-p exemplo --test caso`',
    '##[error]Process completed with exit code 101.',
  ].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.ok(linhas.includes('test caso_exemplo_aceito ... FAILED'));
  assert.ok(linhas.some((l) => l.includes('panicked at tests/caso.rs:607:1:')));
  assert.ok(linhas.includes('  left: `["ERR001"]`, '));
  const inicio = linhas.indexOf('minimal failing input: itens = [');
  assert.deepEqual(linhas.slice(inicio, inicio + bloco.length), bloco);
  assert.ok(linhas.includes('error: test failed, to rerun pass `-p exemplo --test caso`'));
  assert.ok(linhas.includes('##[error]Process completed with exit code 101.'));
  assert.ok(!linhas.some((l) => l.includes('stack backtrace')));
  assert.doesNotMatch(linhas.join('\n'), /\u001b/);
});

test('resumirLog: prioridade no limite de 80 linhas: a entrada vem antes dos testes FAILED', () => {
  const testes = Array.from({ length: 100 }, (_, n) => `test t${n} ... FAILED`);
  const log = [
    ...testes,
    'minimal failing input: w = 1',
    '    dados = 3',
    '    ok = true',
    '',
  ].join('\n');
  const linhas = resumirLog(log).split('\n');
  // A entrada fica fora das 80 linhas: 80 testes FAILED e o bloco inteiro.
  assert.equal(linhas.length, 83);
  const inicio = linhas.indexOf('minimal failing input: w = 1');
  assert.equal(inicio, 80);
  assert.deepEqual(linhas.slice(inicio, inicio + 3), ['minimal failing input: w = 1', '    dados = 3', '    ok = true']);
  assert.equal(linhas.filter((l) => l.startsWith('test t')).length, 80);
});

test('resumirLog: no limite, testes FAILED vêm antes dos pânicos, e só os 3 últimos pânicos entram, antes das linhas de erro', () => {
  const testes = Array.from({ length: 20 }, (_, n) => `test t${n} ... FAILED`);
  const panicos = Array.from({ length: 5 }, (_, n) => panicoProptest(n)).flat();
  const erros = Array.from({ length: 100 }, (_, n) => `error ${n}`);
  const linhas = resumirLog([...testes, ...panicos, ...erros].join('\n')).split('\n');
  assert.equal(linhas.length, 80);
  assert.equal(linhas.filter((l) => l.startsWith('test t')).length, 20);
  assert.ok(!linhas.some((l) => l.includes('caso 0') || l.includes('caso 1')));
  assert.ok(linhas.some((l) => l.includes('caso 2')) && linhas.some((l) => l.includes('caso 4')));
  assert.ok(linhas.includes('error 47'));
  assert.ok(!linhas.includes('error 48'));
});

// Bloco de entrada com n linhas (a primeira é o cabeçalho do proptest), depois uma linha em branco.
function blocoDeEntrada(n) {
  return [
    'minimal failing input: itens = [',
    ...Array.from({ length: n - 1 }, (_, k) => `    Item { x: ${k} mm },`),
  ];
}

test('bloco de 73 linhas sai inteiro, com a primeira e a última', () => {
  const bloco = blocoDeEntrada(73);
  const linhas = resumirLog([...bloco, ''].join('\n')).split('\n');
  assert.equal(linhas.length, 73);
  assert.equal(linhas[0], bloco[0]);
  assert.equal(linhas[72], bloco[72]);
  assert.ok(!linhas.includes(AVISO_ENTRADA));
});

test('bloco de 150 linhas sai inteiro, sem aviso', () => {
  const linhas = resumirLog([...blocoDeEntrada(150), ''].join('\n')).split('\n');
  assert.equal(linhas.length, 150);
  assert.ok(!linhas.includes(AVISO_ENTRADA));
});

test('bloco de 151 linhas sai cortado nas 150 primeiras, com o aviso', () => {
  const bloco = blocoDeEntrada(151);
  const linhas = resumirLog(bloco.join('\n')).split('\n');
  assert.equal(linhas.length, 151);
  assert.deepEqual(linhas.slice(0, 150), bloco.slice(0, 150));
  assert.equal(linhas[150], AVISO_ENTRADA);
});

test('resumo de 80 falhas mais bloco de 73 não perde nem as falhas nem a entrada', () => {
  const falhas = Array.from({ length: 80 }, (_, n) => `test f${n} ... FAILED`);
  const bloco = blocoDeEntrada(73);
  const linhas = resumirLog([...falhas, ...bloco, ''].join('\n')).split('\n');
  assert.equal(linhas.filter((l) => l.startsWith('test f')).length, 80);
  assert.equal(linhas[linhas.length - 1], bloco[72]);
  assert.equal(linhas.length, 80 + 73);
  assert.ok(!linhas.includes(AVISO_ENTRADA));
});

test('corpo cortado sem a entrada leva o aviso da entrada', () => {
  const resumoGrande = Array.from({ length: 80 }, () => 'l'.repeat(299)).join('\n');
  const jobs = [
    ...Array.from({ length: 4 }, (_, n) => ({ nome: `grande ${n}`, url: 'u', passos: ['p'], resumo: resumoGrande })),
    { nome: 'entrada', url: 'u', passos: ['p'], resumo: blocoDeEntrada(5).join('\n') },
  ];
  const corpo = corpoDaFalha({ run: evento().workflow_run, repo: REPO, jobs });
  assert.ok(corpo.length <= 60000);
  assert.ok(corpo.includes('Resumos cortados'));
  assert.ok(corpo.includes(AVISO_ENTRADA));
});

test('corpo que mantém a entrada não traz o aviso da entrada', () => {
  const jobs = [{ nome: 'entrada', url: 'u', passos: ['p'], resumo: blocoDeEntrada(5).join('\n') }];
  const corpo = corpoDaFalha({ run: evento().workflow_run, repo: REPO, jobs });
  assert.ok(!corpo.includes(AVISO_ENTRADA));
  assert.ok(corpo.includes('minimal failing input: itens = ['));
});

const FIM_DO_PASSO = '##[error]Process completed with exit code 1.';

test('só ##[error]: sai a stack antes dele e o ##[error], sem a limpeza do job', () => {
  const stack = [
    'AssertionError [ERR_ASSERTION]: esperado 1, veio 2',
    ...Array.from({ length: 11 }, (_, k) => `    at funcao${k} (teste/exemplo.js:${10 + k}:5)`),
  ];
  const log = [...stack, FIM_DO_PASSO, 'Post job cleanup.', '[command]/usr/bin/git version'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), [...stack, FIM_DO_PASSO]);
});

test('só ##[error] com 60 linhas antes: saem as 40 últimas', () => {
  const antes = Array.from({ length: 60 }, (_, n) => `saida ${n}`);
  const log = [...antes, FIM_DO_PASSO, 'Post job cleanup.'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), [...antes.slice(20), FIM_DO_PASSO]);
});

test('linha FALHOU presente: comportamento de hoje, sem a regra do ##[error]', () => {
  const log = ['FALHOU x', 'saida comum 1', 'saida comum 2', FIM_DO_PASSO, 'Post job cleanup.'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), ['FALHOU x', FIM_DO_PASSO]);
});

test('linha error: could not compile presente: comportamento de hoje, sem a regra do ##[error]', () => {
  const log = ['error: could not compile `x`', 'saida comum', FIM_DO_PASSO, 'Post job cleanup.'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), ['error: could not compile `x`', FIM_DO_PASSO]);
});

test('##[error] na primeira linha: sai só o ##[error]', () => {
  const log = [FIM_DO_PASSO, 'Post job cleanup.'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), [FIM_DO_PASSO]);
});

test('duas linhas ##[error] iguais: sai uma só', () => {
  const log = ['stack linha', '##[error]Falha x', '##[error]Falha x', 'Post job cleanup.'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), ['stack linha', '##[error]Falha x']);
});

test('só ##[error]: a linha antes e a de erro saem cortadas em 300 e com crases trocadas', () => {
  const longa = `##[error]${'x'.repeat(400)} \`\`\`y\`\`\``;
  const log = ['antes ```z```', longa].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.equal(linhas[0], "antes '''z'''");
  assert.equal(linhas[1].length, 300);
  assert.ok(linhas[1].endsWith('…'));
});

const TAP_COM_FALHA = [
  'TAP version 13',
  'ok 1 - primeiro passa',
  'not ok 2 - hash: <script> vazio',
  '  ---',
  "  error: 'hash diferente'",
  "  expected: 'sha256-abc'",
  "  actual: 'sha256-xyz'",
  '  ...',
  'not ok 3 - grupo que quebrou',
  '  ok 1 - filho',
  '1..3',
  '# fail 2',
].join('\n');

test('TAP: sai o not ok com YAML até o ..., e o not ok de grupo; o ok passa fora', () => {
  const linhas = resumirLog(TAP_COM_FALHA).split('\n');
  assert.ok(linhas.includes('not ok 2 - hash: <script> vazio'));
  assert.ok(linhas.includes("  error: 'hash diferente'"));
  assert.ok(linhas.includes("  expected: 'sha256-abc'"));
  assert.ok(linhas.includes("  actual: 'sha256-xyz'"));
  assert.ok(linhas.includes('  ...'));
  assert.ok(linhas.includes('not ok 3 - grupo que quebrou'));
  assert.ok(!linhas.includes('ok 1 - primeiro passa'));
});

test('TAP sem ... corta em 20 linhas', () => {
  const log = ['not ok 1 - sem fim', ...Array.from({ length: 30 }, (_, n) => `  linha ${n}`)].join('\n');
  const linhas = resumirLog(log).split('\n');
  assert.deepEqual(linhas, ['not ok 1 - sem fim', ...Array.from({ length: 19 }, (_, n) => `  linha ${n}`)]);
});

test('TAP: not ok com # TODO ou # SKIP não conta como falha', () => {
  const log = ['not ok 3 - x # TODO', '  detalhe', 'not ok 4 - y # SKIP', '  detalhe', 'FALHOU algo'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), ['FALHOU algo']);
});

test('✖ conta como linha de teste, também com espaço antes', () => {
  const log = ['saida antes', '✖ nome do teste (1.2ms)', '  ✖ indentado (2ms)', '  detalhe do ✖', 'saida depois'].join('\n');
  assert.deepEqual(resumirLog(log).split('\n'), ['✖ nome do teste (1.2ms)', '  ✖ indentado (2ms)']);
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

test('paginação: 101 comentários, a marca da página 2 conta e o sucesso comenta uma vez', async () => {
  const comentarios = [{ body: '<!-- voltou -->' }];
  for (let i = 2; i <= 100; i++) comentarios.push({ body: `comentário ${i}` });
  comentarios.push({ body: '<!-- rodada:4001 -->' });
  const gh = criarGitHubFalso({
    issues: [{ number: 100, title: 'main vermelha: CI', labels: ['main-vermelha'], body: '<!-- rodada:4000 -->', comments: comentarios }],
  });
  assert.equal((await rodar(gh, { id: 5000, conclusao: 'success' })).acao, 'voltou');
  assert.equal((await rodar(gh, { id: 5001, conclusao: 'success' })).acao, 'nada');
  assert.equal(marcasVoltou(gh.estado.issues[0]).length, 2);
});

test('paginação: 250 comentários, a marca da última página conta', async () => {
  const comentarios = [{ body: '<!-- voltou -->' }];
  for (let i = 2; i <= 249; i++) comentarios.push({ body: `comentário ${i}` });
  comentarios.push({ body: '<!-- rodada:4001 -->' });
  const gh = criarGitHubFalso({
    issues: [{ number: 100, title: 'main vermelha: CI', labels: ['main-vermelha'], body: '', comments: comentarios }],
  });
  assert.equal((await rodar(gh, { id: 5000, conclusao: 'success' })).acao, 'voltou');
  assert.equal(marcasVoltou(gh.estado.issues[0]).length, 2);
});

test('paginação: depois de 100 marcas voltou, uma falha nova é reconhecida', async () => {
  const comentarios = Array.from({ length: 100 }, () => ({ body: '<!-- voltou -->' }));
  comentarios.push({ body: '<!-- rodada:4001 -->' });
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    issues: [{ number: 100, title: 'main vermelha: CI', labels: ['main-vermelha'], body: '', comments: comentarios }],
  });
  assert.equal((await rodar(gh, { id: 4001 })).acao, 'ja-avisada');
  assert.equal((await rodar(gh, { id: 4002 })).acao, 'comentou');
  assert.equal(issuesCriadas(gh).length, 0);
});

test('paginação: a issue aberta está na página 2 da lista e é achada', async () => {
  const outras = Array.from({ length: 100 }, (_, i) => ({
    number: 1000 + i,
    title: `outra ${i}`,
    labels: ['main-vermelha'],
    body: '',
  }));
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    issues: [...outras, { number: 300, title: 'main vermelha: CI', labels: ['main-vermelha'], body: '' }],
  });
  const r = await rodar(gh, {});
  assert.equal(r.acao, 'comentou');
  assert.equal(issuesCriadas(gh).length, 0);
});

test('paginação: o job que falhou está na página 2 da lista de jobs', async () => {
  const jobs = [
    ...Array.from({ length: 100 }, (_, i) => ({ id: i + 1, name: `ok ${i}`, conclusion: 'success', steps: [] })),
    JOB_FALHO,
  ];
  const gh = criarGitHubFalso({ jobs, logs: { 9001: LOG_SORTEADO } });
  await rodar(gh, {});
  assert.match(issuesCriadas(gh)[0].corpo.body, /### verificar \(ubuntu-latest\)/);
});

test('falha de API tenta de novo em 500 e espera 1 s e 3 s', async () => {
  const esperas = [];
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    falhar: { 'POST /repos/o/r/issues': [500, 500] },
  });
  const r = await rodar(gh, {}, { esperar: async (ms) => esperas.push(ms) });
  assert.equal(r.acao, 'criou');
  assert.deepEqual(esperas, [1000, 3000]);
  assert.equal(issuesCriadas(gh).length, 3);
});

test('falha de API desiste depois de 3 tentativas e sai com erro', async () => {
  const esperas = [];
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    falhar: { 'POST /repos/o/r/issues': [500, 500, 500] },
  });
  await assert.rejects(rodar(gh, {}, { esperar: async (ms) => esperas.push(ms) }), { status: 500 });
  assert.deepEqual(esperas, [1000, 3000]);
  assert.equal(issuesCriadas(gh).length, 3);
});

test('429 é tentado de novo', async () => {
  const esperas = [];
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    falhar: { 'POST /repos/o/r/issues': [429] },
  });
  const r = await rodar(gh, {}, { esperar: async (ms) => esperas.push(ms) });
  assert.equal(r.acao, 'criou');
  assert.deepEqual(esperas, [1000]);
});

test('erro de rede é tentado de novo', async () => {
  const esperas = [];
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    falhar: { 'POST /repos/o/r/issues': ['rede'] },
  });
  const r = await rodar(gh, {}, { esperar: async (ms) => esperas.push(ms) });
  assert.equal(r.acao, 'criou');
  assert.deepEqual(esperas, [1000]);
});

test('só vale marca escrita pelo github-actions[bot]: visitante não faz a falha sumir', async () => {
  const gh = criarGitHubFalso({
    jobs: [JOB_FALHO],
    logs: { 9001: LOG_SORTEADO },
    issues: [
      {
        number: 100,
        title: 'main vermelha: CI',
        labels: ['main-vermelha'],
        body: '',
        comments: [{ body: '<!-- rodada:5001 -->', user: VISITANTE }],
      },
    ],
  });
  const r = await rodar(gh, { id: 5001 });
  assert.equal(r.acao, 'comentou');
  const postado = postsEm(gh, '/repos/o/r/issues/100/comments');
  assert.equal(postado.length, 1);
});

test('sucesso de rodada mais antiga que a última falha não comenta voltou', async () => {
  const gh = criarGitHubFalso({
    issues: [{ number: 100, title: 'main vermelha: CI', labels: ['main-vermelha'], body: '<!-- rodada:5010 -->' }],
  });
  const r = await rodar(gh, { id: 5005, conclusao: 'success' });
  assert.equal(r.acao, 'nada');
  assert.equal(postsEm(gh, '/repos/o/r/issues/100/comments').length, 0);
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
