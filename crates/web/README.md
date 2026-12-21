# Axiordos Arq no iPad (`crates/web`)

PWA que abre um `.axarq` no iPad e mostra o resumo e a planta do primeiro nível. As telas são
Leptos (Rust, CSR); o núcleo é o `arquivo` e o `cad2d` do workspace. Nesta etapa (T0-c1) nada é
gravado no aparelho: o projeto fica só na memória da aba.

## Compilar, servir e testar

```sh
# Ferramenta (não é dependência do projeto): uma vez só
cargo install trunk --locked

# Build de produção em crates/web (gera dist/, que não entra no git)
cd crates/web
trunk build --release

# Testes da lógica (rodam no Linux, sem navegador)
cargo test -p web            # na raiz do repositório

# Servir dist/ e testar no navegador (Chromium do Playwright já instalado; não rode `playwright install`)
NODE_PATH=/opt/node-tools/node_modules node testes/abrir.mjs
```

O teste do navegador envia `crates/arquivo/tests/dados/exemplo-v22.axarq`, confere o resumo, a
planta, o service worker e o console, e grava a captura em `/mnt/project-files/webapp-wasm/t0/telas-c1/`
(ou na pasta dada em `AXIORDOS_CAPTURAS`). Em caso de falha, a captura vai para `target/falha-web.png`.

## Onde fica o quê

- `src/abrir.rs`: bytes do `.axarq` → projeto (`DocumentoLocal::importar` + `abrir` em memória).
- `src/resumo.rs`, `src/planta.rs`: números do projeto e planta em SVG (sem `web_sys`).
- `src/gesto.rs`: zoom e arrasto pelo toque (um dedo desloca, dois dedos pinçam).
- `src/relogio.rs`: relógio do navegador (`Date.now()`, `performance.now()`).
- `src/tela.rs`: as telas em Leptos.
- `index.html`: casca, CSS, meta viewport do iPad, registro do service worker.
- `sw.js`: service worker (navegação com rede primeiro; o resto com cache primeiro).
- `manifest.webmanifest`, `icones/`: instalação na tela inicial. Os ícones saem do desenho da marca
  em `crates/app/icones/marca/`.
