#!/usr/bin/env python3
"""Relatório de licenças das bibliotecas do vcpkg (Windows): lê share/<porta>/copyright.

Uso: licencas_vcpkg.py <pasta-instalada-do-vcpkg, com share/> [--saida relatorio.md]

Cada porta do vcpkg traz o arquivo `copyright` com o texto da licença. Sai com código 1 se houver
pendência, e então um humano abre o arquivo e decide:
- GPL, AGPL ou LGPL (a LGPL também é pendência), salvo a porta de licença dupla de `DUPLAS` com a frase;
- porta sem arquivo `copyright`;
- licença dupla fora de `DUPLAS`, ou sem a frase esperada.
Porta é a pasta com `vcpkg.spdx.json` ou com `copyright`; pasta sem nenhum dos dois é ignorada.
Uma pasta `share` sem nenhuma porta é erro.
"""
import os
import re
import sys


# Portas de licença dupla que aceitamos pela licença BSD. A porta só passa se estiver aqui E o
# `copyright` trouxer a frase (quebras de linha e espaços repetidos contam como um espaço só).
DUPLAS = {"zstd": "ZSTD is dual licensed under BSD and GPLv2"}

# GPL, AGPL e LGPL (a sigla, em qualquer caixa) e o nome por extenso da família GNU.
RE_COPYLEFT = re.compile(r"(?<![A-Za-z])[LA]?GPL|General Public Licen[sc]e", re.IGNORECASE)


def avaliar(porta, texto):
    """Devolve (observação do relatório, se a porta é pendência)."""
    frase = DUPLAS.get(porta)
    if frase and frase in " ".join(texto.split()):
        return "licença dupla: usamos a BSD", False
    if RE_COPYLEFT.search(texto):
        return "**menciona GPL/AGPL/LGPL: conferir**", True
    return "sem GPL", False


def main():
    args = sys.argv[1:]
    saida = None
    if "--saida" in args:
        i = args.index("--saida")
        saida = args[i + 1]
        del args[i : i + 2]
    if len(args) != 1:
        raise SystemExit(__doc__)
    share = os.path.join(args[0], "share")
    if not os.path.isdir(share):
        raise SystemExit(f"FALHOU: não achei a pasta {share}")
    linhas = ["# Licenças das bibliotecas do vcpkg (Windows)\n", "| Porta | Observação |", "|---|---|"]
    problemas = []
    portas = 0
    for nome in sorted(os.listdir(share)):
        pasta = os.path.join(share, nome)
        caminho = os.path.join(pasta, "copyright")
        if not (os.path.isfile(caminho) or os.path.isfile(os.path.join(pasta, "vcpkg.spdx.json"))):
            continue  # não é porta do vcpkg
        portas += 1
        if not os.path.isfile(caminho):
            problemas.append(nome)
            linhas.append(f"| {nome} | **sem arquivo copyright (conferir)** |")
            continue
        with open(caminho, encoding="utf-8", errors="replace") as f:
            texto = f.read()
        obs, pendente = avaliar(nome, texto)
        if pendente:
            problemas.append(nome)
        primeira = next((l.strip() for l in texto.splitlines() if l.strip()), "")[:80]
        linhas.append(f"| {nome} | {obs} ({primeira}) |")
    if portas == 0:
        raise SystemExit(f"FALHOU: nenhuma porta do vcpkg em {share} (conferir)")
    linhas.append("\n## Resultado\n")
    linhas.append(
        ("**Pendências para revisão humana:** " + ", ".join(problemas))
        if problemas
        else "Nenhuma menção a GPL, AGPL nem LGPL."
    )
    texto = "\n".join(linhas) + "\n"
    print(texto)
    if saida:
        with open(saida, "w", encoding="utf-8") as f:
            f.write(texto)
    sys.exit(1 if problemas else 0)


if __name__ == "__main__":
    main()
