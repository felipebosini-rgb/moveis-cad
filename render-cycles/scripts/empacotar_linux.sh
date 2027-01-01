#!/usr/bin/env bash
# Monta a pasta distribuível do axiordos-render no Linux: o binário e as bibliotecas dinâmicas que
# ele carrega e que não são do núcleo do sistema (glibc, libstdc++, libgcc). Depois prova a pasta: RPATH
# exatamente $ORIGIN/../lib, sem LD_LIBRARY_PATH, cada biblioteca do pacote carregada de lib/, e as falhas
# (sem o device de CPU, destino que é pasta, disco cheio) com código 1 e sem arquivo de saída.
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

# 1. RPATH exatamente $ORIGIN/../lib (e nenhum RUNPATH).
ENTRADAS=$(readelf -d "$SAIDA/bin/axiordos-render" | grep -E '\((RPATH|RUNPATH)\)' \
  | sed -E 's/.*\((RPATH|RUNPATH)\)[ ]+Library (rpath|runpath): \[(.*)\]$/\1 \3/')
if [ "$ENTRADAS" != 'RPATH $ORIGIN/../lib' ]; then
  echo "FALHOU: o binário tem de ter só RPATH [\$ORIGIN/../lib]; veio: $ENTRADAS" >&2
  exit 1
fi
# 2. ldd sem LD_LIBRARY_PATH: tudo tem de sair de lib/ da pasta, ou do sistema (/lib, /lib64, /usr).
LIB_REAL=$(realpath -m "$SAIDA/lib")
FORA_DO_PACOTE=$(env -u LD_LIBRARY_PATH ldd "$SAIDA/bin/axiordos-render" | awk '/=>/ {print $3}' | while read -r p; do
  r=$(realpath -m "$p")
  case "$r" in "$LIB_REAL"/*|/lib/*|/lib64/*|/usr/*) ;; *) echo "$r" ;; esac
done)
if [ -n "$FORA_DO_PACOTE" ]; then
  echo "FALHOU: bibliotecas de fora da pasta distribuível:" >&2; echo "$FORA_DO_PACOTE" >&2; exit 1
fi

if [ -n "$CENA" ]; then
  LIMPAR=""
  if [ -n "${OIDN_DIR:-}" ]; then LIMPAR="--limpar 1"; fi
  # 3. Prova com LD_DEBUG=libs: cada biblioteca que existe em lib/ tem de ser carregada de lib/.
  TESTE=$(mktemp -d)
  env -u LD_LIBRARY_PATH LD_DEBUG=libs "$SAIDA/bin/axiordos-render" "$CENA" --saida "$TESTE/prova.png" $LIMPAR --silencioso 2> "$TESTE/ld.txt"
  CARREGADAS=$(grep 'calling init:' "$TESTE/ld.txt" | sed 's/.*calling init: //' | sort -u || true)
  while read -r c; do
    [ -n "$c" ] || continue
    r=$(realpath -m "$c")
    case "$r" in
      "$LIB_REAL"/*) ;;
      /lib/*|/lib64/*|/usr/*)
        if [ -e "$SAIDA/lib/$(basename "$c")" ]; then
          echo "FALHOU: $(basename "$c") existe no pacote e foi carregada de $r" >&2; exit 1
        fi ;;
      *) echo "FALHOU: biblioteca carregada de fora do pacote: $r" >&2; exit 1 ;;
    esac
  done <<< "$CARREGADAS"
  rm -rf "$TESTE"
  echo "a pasta roda sozinha (sem LD_LIBRARY_PATH; cada biblioteca do pacote carregada de lib/)"
fi
if [ -n "$CENA" ] && [ -n "${OIDN_DIR:-}" ]; then
  # 4. Sem o dispositivo de CPU do OIDN: código 1, a mensagem do OpenImageDenoise, e nenhum arquivo de saída.
  TESTE=$(mktemp -d)
  cp -a "$SAIDA" "$TESTE/copia"
  rm -f "$TESTE/copia/lib/libOpenImageDenoise_device_cpu.so.2.3.3"
  set +e
  env -u LD_LIBRARY_PATH "$TESTE/copia/bin/axiordos-render" "$CENA" --saida "$TESTE/sem_device.png" --limpar 1 --silencioso 2>"$TESTE/erro.txt"
  CODIGO=$?
  set -e
  [ "$CODIGO" -ne 0 ] || { echo "FALHOU: sem o device_cpu o render devia sair com erro" >&2; exit 1; }
  grep -q 'OpenImageDenoise' "$TESTE/erro.txt" || { echo "FALHOU: sem a mensagem do OpenImageDenoise" >&2; cat "$TESTE/erro.txt" >&2; exit 1; }
  if [ -e "$TESTE/sem_device.png" ] || [ -e "$TESTE/sem_device.parcial.png" ]; then
    echo "FALHOU: o render sem o device_cpu deixou arquivo de saída" >&2; exit 1
  fi
  echo "sem o device_cpu: código $CODIGO, mensagem do OpenImageDenoise e nenhum arquivo de saída"
  rm -rf "$TESTE"
  # 5. Destino que é pasta: falha antes do render (a mensagem é do destino), pasta intacta.
  TESTE=$(mktemp -d)
  mkdir "$TESTE/destino_pasta"
  set +e
  env -u LD_LIBRARY_PATH "$SAIDA/bin/axiordos-render" "$CENA" --saida "$TESTE/destino_pasta" --silencioso 2>"$TESTE/pasta.txt"
  CODIGO=$?
  set -e
  [ "$CODIGO" -ne 0 ] || { echo "FALHOU: destino que é pasta devia sair com erro" >&2; exit 1; }
  grep -q 'não consigo gravar' "$TESTE/pasta.txt" || { echo "FALHOU: sem a mensagem de destino" >&2; cat "$TESTE/pasta.txt" >&2; exit 1; }
  [ -d "$TESTE/destino_pasta" ] || { echo "FALHOU: a pasta de destino foi alterada" >&2; exit 1; }
  echo "destino que é pasta: código $CODIGO, falhou antes do render, pasta intacta"
  rm -rf "$TESTE"
  # 6. Disco cheio simulado (limite de tamanho de arquivo 0): falha, e nem PNG nem métricas ficam.
  TESTE=$(mktemp -d)
  # stderr por pipe (a substituição de comando): com o limite de arquivo em 0, o stderr em arquivo se perderia.
  set +e
  MSG=$( (trap '' XFSZ; ulimit -f 0; env -u LD_LIBRARY_PATH "$SAIDA/bin/axiordos-render" "$CENA" --saida "$TESTE/cheio.png" --metricas "$TESTE/cheio.json" --silencioso) 2>&1 )
  CODIGO=$?
  set -e
  [ "$CODIGO" -ne 0 ] || { echo "FALHOU: com disco cheio o render devia sair com erro" >&2; exit 1; }
  echo "$MSG" | grep -q 'não consegui gravar' || { echo "FALHOU: com disco cheio, sem a mensagem de gravação: $MSG" >&2; exit 1; }
  if [ -e "$TESTE/cheio.png" ] || [ -e "$TESTE/cheio.json" ] || find "$TESTE" -name '*.parcial*' | grep -q .; then
    echo "FALHOU: com disco cheio ficou arquivo de saída ou parcial" >&2; exit 1
  fi
  echo "disco cheio simulado: código $CODIGO, mensagem de gravação, nenhum arquivo de saída nem parcial"
  rm -rf "$TESTE"
fi
