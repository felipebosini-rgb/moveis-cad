#!/usr/bin/env python3
"""Relatório de licenças das bibliotecas do vcpkg (Windows): lê share/<porta>/copyright.

Uso: licencas_vcpkg.py <pasta-instalada-do-vcpkg, com share/> [--saida relatorio.md]

Cada porta do vcpkg traz o arquivo `copyright` com o texto da licença. O script procura menções
a GPL/AGPL (a LGPL é listada à parte: biblioteca dinâmica sob LGPL é permitida). Sai com código 1
se achar GPL/AGPL: então um humano abre o arquivo e decide.
"""
import os
import re
import sys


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
    linhas = ["# Licenças das bibliotecas do vcpkg (Windows)\n", "| Porta | Observação |", "|---|---|"]
    problemas = []
    for porta in sorted(os.listdir(share)):
        caminho = os.path.join(share, porta, "copyright")
        if not os.path.isfile(caminho):
            continue
        texto = open(caminho, encoding="utf-8", errors="replace").read()
        gpl = re.search(r"(?<!Lesser )(?<!Library )(GNU (Affero )?General Public License|\bA?GPL[- ]?v?[23])", texto)
        lgpl = re.search(r"Lesser General Public|Library General Public|\bLGPL", texto)
        obs = []
        if gpl:
            obs.append("**menciona GPL/AGPL: conferir**")
            problemas.append(porta)
        if lgpl:
            obs.append("menciona LGPL")
        primeira = next((l.strip() for l in texto.splitlines() if l.strip()), "")[:80]
        linhas.append(f"| {porta} | {'; '.join(obs) or 'sem GPL'} ({primeira}) |")
    linhas.append("\n## Resultado\n")
    linhas.append(
        ("**Pendências para revisão humana:** " + ", ".join(problemas))
        if problemas
        else "Nenhuma menção a GPL/AGPL."
    )
    texto = "\n".join(linhas) + "\n"
    print(texto)
    if saida:
        open(saida, "w", encoding="utf-8").write(texto)
    sys.exit(1 if problemas else 0)


if __name__ == "__main__":
    main()
