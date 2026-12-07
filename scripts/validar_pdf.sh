#!/usr/bin/env bash
# Confere PDFs gerados pelo cad2d com as ferramentas externas que existirem na máquina (etapa 6B,
# parte 2). Só ferramenta local de conferência: nada daqui entra no projeto e os testes do cargo
# NÃO dependem dela.
#
#   scripts/validar_pdf.sh arquivo.pdf [outro.pdf ...]
#
# Usa, se estiverem instaladas: `qpdf --check` (estrutura, referências, fluxos), `pdfinfo` (tamanho
# da folha, páginas, metadados) e `pdftotext` (o texto invisível: acentos do português). Para
# conferir também o pdf.js e as camadas, ver "Etapa 6B, parte 2 (PDF)" no docs/cad2d-rastreio.md.
set -u
if [ "$#" -eq 0 ]; then
    echo "uso: $0 arquivo.pdf [outro.pdf ...]" >&2
    exit 2
fi
status=0
for pdf in "$@"; do
    echo "== $pdf"
    if command -v qpdf >/dev/null 2>&1; then
        qpdf --check "$pdf" || status=1
    else
        echo "(qpdf não instalado: estrutura não conferida)"
    fi
    if command -v pdfinfo >/dev/null 2>&1; then
        pdfinfo "$pdf" | grep -E "^(Title|Author|Pages|Page size|PDF version)" || status=1
    fi
    if command -v pdftotext >/dev/null 2>&1; then
        echo "-- texto (primeiras linhas):"
        pdftotext -layout "$pdf" - | grep -v '^\s*$' | head -8
    fi
done
exit "$status"
