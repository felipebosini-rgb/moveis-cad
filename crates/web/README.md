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
planta, a recusa de arquivo inválido e de arquivo grande demais, o console e o service worker. Também
confere o modo sem internet (primeira visita, depois offline) e a troca de cache quando o build muda.
A captura vai para `/tmp`; para gravar na pasta do projeto, passe `AXIORDOS_CAPTURAS=/caminho`.

A vista 3D (aba "3D") é testada com WebGPU por software. As flags do Chromium estão em `ARGS_WEBGPU`
no teste: com `--use-angle=swiftshader` o dispositivo é perdido logo depois do primeiro quadro (também
numa página mínima, sem o programa); com o SwiftShader pelo Vulkan (`--use-angle=vulkan`) ele se mantém.
O teste confere o desenho (não vazio), a órbita, o pinça, o "Ajustar", a perda da placa com o "Tentar de
novo" e a mensagem sem WebGPU (apaga `navigator.gpu`). A vista usa a obra com móveis
(`testes/dados/obra-com-moveis.axarq`) e confere que os móveis aparecem comparando com a mesma obra sem
móveis. Também confere que cada dispositivo de GPU é destruído ao sair da aba (motivo `destroyed`), que a
órbita volta igual ao reabrir a aba, a altura da área 3D (500 px ou mais no iPad) e a mensagem com o
adaptador nulo. Também mede a memória do wasm antes e depois da 3D. Em caso de falha, a captura vai para
`target/falha-web.png`.

As fixtures `testes/dados/obra-*.axarq` são geradas pelo motor (`editor::exemplo::projeto_de_exemplo_com_obra`)
com `cargo test -p editor --test fixture_web -- --ignored`.

Perfil do build do PWA: `[profile.web-release]` no `Cargo.toml` da raiz (LTO, `codegen-units = 1`,
`opt-level = "z"`), ligado pelo `data-cargo-profile` no `index.html`. O app desktop não usa esse perfil.

## Offline e atualização (service worker)

- `Trunk.toml` tem um gancho `post_build` que roda `gerar-sw.sh`. Ele escreve no `sw.js` do build a
  versão do cache (hash do conteúdo do build) e a lista de todos os arquivos (com os nomes que levam
  hash, como o `.wasm` e o `.js`). Sem isso, o `.wasm` e o `.js` não entrariam no cache na primeira
  visita.
- `install` pré-carrega o build inteiro; `activate` apaga os caches de outras versões. Um build novo
  troca o cache por inteiro.
- Troca imediata: o service worker novo assume logo (`skipWaiting` e `clients.claim`). A aba aberta
  continua com o código que já carregou, e o projeto em memória não se perde; a próxima carga usa o
  build novo. Escolha feita para o caso de só haver memória; quando o projeto for gravado (c3), revisar.
- Navegação sem internet responde com o `index.html` da mesma versão de cache. Navegação nunca entra
  no cache, então uma página de outro build não se mistura.
- `Trunk.toml` tem `public_url = "./"`: o build também roda numa subpasta do servidor (por exemplo `/arq/`).

## Limites ao abrir no iPad

`src/abrir.rs`, constante `LIMITES_IPAD`: 256 MiB descompactados no total, 64 MiB por recurso,
32 MiB por JSON e 64 MiB de JSON no total. Com isso, o maior arquivo aceito (`max_arquivo` do
`arquivo`) fica em torno de 286 MiB. O tamanho do arquivo é conferido por `File.size()` antes de ler,
e a tela mostra "Arquivo grande demais para abrir no iPad (N MB)". Se um pânico acontecer, a página
mostra "Ocorreu um erro interno. Recarregue a página." em vez de ficar em "Abrindo o projeto…".

## Onde fica o quê

- `src/abrir.rs`: bytes do `.axarq` → projeto (`DocumentoLocal::importar` + `abrir` em memória), com os limites do iPad.
- `src/resumo.rs`, `src/planta.rs`: números do projeto e planta em SVG (sem `web_sys`).
- `src/gesto.rs`: zoom e arrasto pelo toque (um dedo desloca, dois dedos pinçam).
- `src/orbita.rs`: giro, zoom e deslocamento da vista 3D pelo toque, e o tamanho do alvo do desenho (lógica pura, testada no Linux).
- `src/vista_3d.rs`: a vista 3D (T0-c2): o `vista3d` desenha com WebGPU numa textura e um passe copia para o `<canvas>`. Só no alvo do navegador (wasm). A cena é leve: chapas e obra, sem decorações importadas, sombreado com arestas (sem Realista nem luz indireta).
- `src/relogio.rs`: relógio do navegador (`Date.now()`, `performance.now()`).
- `src/tela.rs`: as telas em Leptos.
- `index.html`: casca, CSS, meta viewport do iPad, registro do service worker.
- `sw.js`: service worker. O bloco entre os marcadores `@@BUILD` é reescrito pelo gancho.
- `Trunk.toml` e `gerar-sw.sh`: configuração do trunk e o gancho que gera a lista e a versão.
- `manifest.webmanifest`, `icones/`: instalação na tela inicial. Os ícones saem do desenho da marca
  em `crates/app/icones/marca/`.
