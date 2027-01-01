#!/usr/bin/env bash
# Monta a pasta distribuível do axiordos-render no Linux: o binário e as bibliotecas dinâmicas que
# ele carrega e que não são do núcleo do sistema (glibc, libstdc++, libgcc). Roda o binário a partir
# dela, só com LD_LIBRARY_PATH, para provar que a pasta basta, e imprime o tamanho.
#
# Uso: empacotar_linux.sh <binario> <pasta-de-saida> [cena.json]
# Com OIDN_DIR (a pasta do OpenImageDenoise de construir_linux.sh), entram também o dispositivo de CPU do
# OIDN (carregado com dlopen, que o ldd não vê) e as licenças do OIDN, e a prova roda com --limpar 1.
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
if [ -n "${OIDN_DIR:-}" ]; then
  [ -f "$OIDN_DIR/lib/libOpenImageDenoise_device_cpu.so.2.3.3" ] || { echo "falta o device_cpu do OIDN em $OIDN_DIR/lib" >&2; exit 1; }
  [ -f "$OIDN_DIR/doc/LICENSE.txt" ] || { echo "faltam as licenças do OIDN em $OIDN_DIR/doc" >&2; exit 1; }
  cp -L "$OIDN_DIR/lib/libOpenImageDenoise_device_cpu.so.2.3.3" "$SAIDA/lib/"
  mkdir -p "$SAIDA/licencas/oidn"
  cp "$OIDN_DIR/doc/LICENSE.txt" "$OIDN_DIR"/doc/third-party-programs*.txt "$SAIDA/licencas/oidn/"
fi
echo "bibliotecas copiadas: $(ls "$SAIDA/lib" | wc -l)"
du -sh "$SAIDA" | awk '{print "tamanho da pasta distribuível: " $1}'
du -sh "$SAIDA/bin" "$SAIDA/lib" | sed 's/^/  /'
# Prova de pasta: sem LD_LIBRARY_PATH, e todas as bibliotecas do binário têm de sair de lib/ da própria pasta
# (ou do sistema). Se o RUNPATH apontar para a árvore de build, a prova reprova.
if ! readelf -d "$SAIDA/bin/axiordos-render" | grep -q 'RUNPATH.*\$ORIGIN/../lib\]$'; then
  echo "FALHOU: o RUNPATH do binário não é \$ORIGIN/../lib só" >&2; readelf -d "$SAIDA/bin/axiordos-render" | grep -i 'runpath' >&2; exit 1
fi
LIB_REAL=$(realpath -m "$SAIDA/lib")
FORA_DO_PACOTE=$(env -u LD_LIBRARY_PATH ldd "$SAIDA/bin/axiordos-render" | awk '/=>/ {print $3}' | while read -r p; do
  r=$(realpath -m "$p")
  case "$r" in "$LIB_REAL"/*|/lib/*|/usr/*) ;; *) echo "$r" ;; esac
done)
if [ -n "$FORA_DO_PACOTE" ]; then
  echo "FALHOU: bibliotecas de fora da pasta distribuível:" >&2; echo "$FORA_DO_PACOTE" >&2; exit 1
fi
if [ -n "$CENA" ]; then
  LIMPAR=""
  if [ -n "${OIDN_DIR:-}" ]; then LIMPAR="--limpar 1"; fi
  env -u LD_LIBRARY_PATH "$SAIDA/bin/axiordos-render" "$CENA" --saida "$SAIDA/prova.png" $LIMPAR --silencioso
  rm -f "$SAIDA/prova.png"
  echo "a pasta roda sozinha (sem LD_LIBRARY_PATH; bibliotecas só de lib/)"
fi
if [ -n "${OIDN_DIR:-}" ] && [ -n "$CENA" ]; then
  # Sem o dispositivo de CPU do OIDN, o render sai com código diferente de 0 e sem arquivo de saída (nem parcial).
  TESTE=$(mktemp -d)
  cp -a "$SAIDA" "$TESTE/copia"
  rm -f "$TESTE/copia/lib/libOpenImageDenoise_device_cpu.so.2.3.3"
  set +e
  env -u LD_LIBRARY_PATH "$TESTE/copia/bin/axiordos-render" "$CENA" --saida "$TESTE/sem_device.png" --limpar 1 --silencioso 2>"$TESTE/erro.txt"
  CODIGO=$?
  set -e
  [ "$CODIGO" -ne 0 ] || { echo "FALHOU: sem o device_cpu o render devia sair com erro" >&2; exit 1; }
  if [ -e "$TESTE/sem_device.png" ] || [ -e "$TESTE/sem_device.parcial.png" ]; then
    echo "FALHOU: o render sem o device_cpu deixou arquivo de saída" >&2; exit 1
  fi
  echo "sem o device_cpu: código $CODIGO e nenhum arquivo de saída: $(head -c 200 "$TESTE/erro.txt" | tr '\n' ' ')"
  rm -rf "$TESTE"
fi
