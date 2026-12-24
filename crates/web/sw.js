// Service worker do Axiordos Arq (PWA do iPad). Guarda a casca do programa no navegador para
// abrir sem internet depois da primeira visita.
//
// Cada build tem a sua versão de cache. O gancho post_build do trunk (gerar-sw.sh, ligado em
// Trunk.toml) troca o bloco entre os marcadores abaixo pela versão (hash do conteúdo do build) e
// pela lista de TODOS os arquivos do build, com os nomes que levam hash. Assim o pré-carregamento
// cobre o .js e o .wasm do build, que na primeira visita o cache-primeiro não veria.
//
// Estratégia:
// - install: pré-carrega a lista inteira do build no cache da versão e assume já (skipWaiting).
// - activate: assume as abas abertas (clients.claim) e apaga os caches de outras versões.
//   Escolha: a troca é imediata, não na próxima abertura. A aba que já está aberta continua com o
//   código que carregou (o .wasm já está na memória, e o projeto aberto não é perdido); a próxima
//   navegação, ou o próximo carregamento, usa o build novo.
// - Navegação (abrir a página, o start_url, ./index.html): rede primeiro. Sem rede, responde com o
//   index.html DESTA versão, que está no mesmo cache que o .js e o .wasm desta versão. Nunca se
//   guarda navegação no cache, então uma página de outro build não entra no cache daqui.
// - O resto do mesmo site (o .wasm, o .js, o manifesto, os ícones): cache primeiro.

// @@BUILD-INICIO@@
const VERSAO_DO_CACHE = 'axiordos-web-fonte';
const PRE_CARGA = [];
// @@BUILD-FIM@@

self.addEventListener('install', (evento) => {
  evento.waitUntil(
    caches.open(VERSAO_DO_CACHE)
      // M11: cada item vai com cache: 'reload', para não pegar do cache do navegador um index.html
      // de build antigo. Se um item falhar, a instalação inteira falha, como antes.
      .then((cache) => cache.addAll(PRE_CARGA.map((u) => new Request(u, { cache: 'reload' }))))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (evento) => {
  evento.waitUntil(
    caches.keys()
      .then((nomes) => Promise.all(nomes.filter((n) => n !== VERSAO_DO_CACHE).map((n) => caches.delete(n))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', (evento) => {
  const pedido = evento.request;
  if (pedido.method !== 'GET' || new URL(pedido.url).origin !== self.location.origin) {
    return;
  }
  if (pedido.mode === 'navigate') {
    evento.respondWith(navegacao(pedido));
  } else {
    evento.respondWith(cachePrimeiro(pedido));
  }
});

async function navegacao(pedido) {
  try {
    return await fetch(pedido);
  } catch (erro) {
    const cache = await caches.open(VERSAO_DO_CACHE);
    return (await cache.match('index.html')) || Response.error();
  }
}

async function cachePrimeiro(pedido) {
  const cache = await caches.open(VERSAO_DO_CACHE);
  // Primeiro a URL exata no cache; se não está, a rede (e guarda). A busca sem `?v=` só entra quando a
  // rede falha: antes dela, um `opfs-worker.js?v=<hash novo>` pegaria o worker velho de outra versão.
  const guardado = await cache.match(pedido);
  if (guardado) {
    return guardado;
  }
  let resposta;
  try {
    resposta = await fetch(pedido);
  } catch (erro) {
    const parecido = await cache.match(pedido, { ignoreSearch: true });
    if (parecido) {
      return parecido;
    }
    throw erro;
  }
  if (resposta.ok) {
    await cache.put(pedido, resposta.clone());
  }
  return resposta;
}
