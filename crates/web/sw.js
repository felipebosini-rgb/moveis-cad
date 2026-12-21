// Service worker do Axiordos Arq (PWA do iPad). Guarda a casca do programa no navegador para
// abrir sem internet depois da primeira visita.
//
// Estratégia:
// - Navegação (a própria página): rede primeiro, e a cópia guardada se não há rede. Assim, com
//   internet, sai sempre a versão nova que aponta para os arquivos novos do build.
// - Os demais arquivos do mesmo site (o .wasm, o .js do build, o manifesto, os ícones): cache
//   primeiro. Os nomes do build levam um hash no nome, então um arquivo novo tem outro nome.
//
// Trocar VERSAO_DO_CACHE força a instalação nova e apaga as cópias antigas. Os nomes do build
// mudam sozinhos, mas esta versão só muda quando o próprio sw.js ou a lista de pré-carga mudar.

const VERSAO_DO_CACHE = 'axiordos-web-v1';
const PRE_CARGA = ['./', 'index.html', 'manifest.webmanifest', 'icones/icone-192.png', 'icones/icone-512.png', 'icones/apple-touch-icon-180.png'];

self.addEventListener('install', (evento) => {
  evento.waitUntil(
    caches.open(VERSAO_DO_CACHE).then((cache) => cache.addAll(PRE_CARGA)).then(() => self.skipWaiting())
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
    evento.respondWith(redePrimeiro(pedido));
  } else {
    evento.respondWith(cachePrimeiro(pedido));
  }
});

async function redePrimeiro(pedido) {
  const cache = await caches.open(VERSAO_DO_CACHE);
  try {
    const resposta = await fetch(pedido);
    if (resposta.ok) {
      cache.put('index.html', resposta.clone());
    }
    return resposta;
  } catch (erro) {
    return (await cache.match(pedido)) || (await cache.match('index.html')) || Response.error();
  }
}

async function cachePrimeiro(pedido) {
  const cache = await caches.open(VERSAO_DO_CACHE);
  const guardado = await cache.match(pedido);
  if (guardado) {
    return guardado;
  }
  const resposta = await fetch(pedido);
  if (resposta.ok) {
    cache.put(pedido, resposta.clone());
  }
  return resposta;
}
