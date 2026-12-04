// Roda o gltf-validator (pacote npm, só para desenvolvimento) em um .glb.
// Uso: node tools/validate_glb.mjs caminho/arquivo.glb
// Instalação: dentro de tools/, `npm install --no-save gltf-validator`.
// Imprime erros e avisos e sai com código 1 se houver erro.

import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import validator from 'gltf-validator';

const path = process.argv[2];
if (!path) {
  console.error('uso: node tools/validate_glb.mjs arquivo.glb');
  process.exit(2);
}

const bytes = new Uint8Array(readFileSync(path));
const report = await validator.validateBytes(bytes, { uri: basename(path), maxIssues: 0 });

const { numErrors, numWarnings, numInfos, numHints } = report.issues;
for (const m of report.issues.messages) {
  const nivel = ['ERRO', 'AVISO', 'INFO', 'DICA'][m.severity] ?? String(m.severity);
  console.log(`${nivel} ${m.code} em ${m.pointer}: ${m.message}`);
}
console.log(`erros: ${numErrors}, avisos: ${numWarnings}, infos: ${numInfos}, dicas: ${numHints}`);
process.exit(numErrors > 0 ? 1 : 0);
