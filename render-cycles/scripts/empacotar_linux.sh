#!/usr/bin/env bash
# Monta a pasta distribuível do axiordos-render no Linux: o binário e as bibliotecas dinâmicas que
# ele carrega e que não são do núcleo do sistema (glibc, libstdc++, libgcc). Roda o binário a partir
# dela, só com LD_LIBRARY_PATH, para provar que a pasta basta, e imprime o tamanho.
#
# Uso: empacotar_linux.sh <binario> <pasta-de-saida> [cena.json]
set -euo pipefail
BIN="$1"
SAIDA="$2"
CENA="${3:-}"
rm -rf "$SAIDA"
mkdir -p "$SAIDA/bin" "$SAIDA/lib"
cp "$BIN" "$SAIDA/bin/"
ldd "$BIN" | awk '/=>/ && $3 ~ /^\// {print $3}' | while read -r lib; do
  case "$(basename "$lib")" in
    libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libgcc_s.so*|libstdc++.so*|libresolv.so*) ;;
    *) cp -L "$lib" "$SAIDA/lib/" ;;
  esac
done
echo "bibliotecas copiadas: $(ls "$SAIDA/lib" | wc -l)"
du -sh "$SAIDA" | awk '{print "tamanho da pasta distribuível: " $1}'
du -sh "$SAIDA/bin" "$SAIDA/lib" | sed 's/^/  /'
if [ -n "$CENA" ]; then
  LD_LIBRARY_PATH="$SAIDA/lib" "$SAIDA/bin/axiordos-render" "$CENA" --saida "$SAIDA/prova.png" --silencioso
  rm -f "$SAIDA/prova.png"
  echo "a pasta roda sozinha (LD_LIBRARY_PATH apontando só para ela)"
fi
