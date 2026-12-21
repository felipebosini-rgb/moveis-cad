#!/bin/sh
# Gancho post_build do trunk (ligado em Trunk.toml). Escreve no sw.js do build a versão do cache e
# a lista de todos os arquivos do build, para o service worker pré-carregar o build inteiro.
#
# A versão é o hash do nome e do conteúdo de cada arquivo do build: se qualquer coisa mudar, a
# versão muda, e o navegador instala o service worker novo, que apaga o cache do build antigo.
#
# Uso: sh gerar-sw.sh <pasta do build>   (o trunk passa a pasta em TRUNK_STAGING_DIR)
# Rodar de novo sobre um build já gerado troca o bloco entre os marcadores, sem duplicar.
set -eu

DIR="${1:-${TRUNK_STAGING_DIR:-}}"
if [ -z "$DIR" ] || [ ! -f "$DIR/sw.js" ]; then
  echo "gerar-sw.sh: pasta do build sem sw.js: '${DIR}'" >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  hash_de() { sha256sum | cut -c1-64; }
else
  hash_de() { shasum -a 256 | cut -c1-64; }
fi

cd "$DIR"
LISTA=$(find . -type f ! -name sw.js ! -path '*/.*' | sed 's|^\./||' | LC_ALL=C sort)
if [ -z "$LISTA" ]; then
  echo "gerar-sw.sh: o build está vazio em '$DIR'" >&2
  exit 1
fi

VERSAO=$(
  printf '%s\n' "$LISTA" | while IFS= read -r arquivo; do
    printf '%s  %s\n' "$(hash_de < "$arquivo")" "$arquivo"
  done | hash_de | cut -c1-16
)

GERADO=$(mktemp)
trap 'rm -f "$GERADO" sw.js.novo' EXIT
{
  printf "const VERSAO_DO_CACHE = 'axiordos-web-%s';\n" "$VERSAO"
  printf 'const PRE_CARGA = [\n'
  printf '%s\n' "$LISTA" | while IFS= read -r arquivo; do
    printf "  './%s',\n" "$arquivo"
  done
  printf '];\n'
} > "$GERADO"

awk -v gerado="$GERADO" '
  /^\/\/ @@BUILD-INICIO@@$/ {
    print
    while ((getline linha < gerado) > 0) print linha
    close(gerado)
    dentro = 1
    next
  }
  /^\/\/ @@BUILD-FIM@@$/ { dentro = 0 }
  !dentro { print }
' sw.js > sw.js.novo
mv sw.js.novo sw.js

echo "gerar-sw.sh: versão $VERSAO, $(printf '%s\n' "$LISTA" | wc -l | tr -d ' ') arquivos em $DIR"
