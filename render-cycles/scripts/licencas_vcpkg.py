#!/usr/bin/env python3
"""Relatório de licenças das bibliotecas do vcpkg (Windows): lê share/<porta>/copyright e vcpkg.spdx.json.

Uso: licencas_vcpkg.py <pasta-instalada-do-vcpkg, com share/> [--saida relatorio.md] [--dlls pasta-dos-exe-e-dll]
Com --dlls, toda DLL da pasta tem de estar no bin/ da instalação (mesmo nome) ou ser uma das três do OpenImageDenoise
(OIDN_DLLS), e as três têm de estar presentes.

Cada porta traz o `copyright` (o texto da licença) e o `vcpkg.spdx.json` (a licença declarada: o campo
licenseConcluded do pacote SPDXRef-port, ou licenseDeclared se faltar ou for NOASSERTION). Sai com código 1
se houver pendência, e então um humano abre o arquivo e decide:
- GPL, AGPL ou LGPL no texto (a porta de licença dupla de DUPLAS, com a frase, é a exceção);
- licença declarada fora de ACEITAS: cada parte separada por " AND " precisa de uma opção aceita entre
  as separadas por " OR ". Parênteses, ou AND e OR juntos, não são interpretados e não passam;
- licença não declarada (salvo porta de CONFERIDAS com a frase no texto);
- porta sem arquivo `copyright`.
Porta é a pasta com `copyright` ou com `vcpkg.spdx.json`; pasta sem nenhum dos dois é ignorada.
Uma pasta `share` sem nenhuma porta é erro.
"""
import json
import os
import re
import sys


# Portas de licença dupla aceitas pela BSD: passam só com a frase no copyright (espaços normalizados).
DUPLAS = {"zstd": "ZSTD is dual licensed under BSD and GPLv2"}

# Porta sem licença declarada que conferimos pelo texto: passa se o copyright tiver a frase.
CONFERIDAS = {"embree": "Apache License"}

# Valores de "licença não declarada" no vcpkg.spdx.json: NOASSERTION, e LicenseRef-vcpkg-null, que o vcpkg
# grava para porta sem licença.
SEM_LICENCA = {"NOASSERTION", "LicenseRef-vcpkg-null"}

# Licenças aceitas (CLAUDE.md). Mais libpng-2.0, IJG e libtiff: permissivas das bibliotecas de imagem,
# aceitas pelo Felipe em 31/12/2026 só para o pacote do Cycles.
ACEITAS = {
    "MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "Zlib", "ISC", "Unlicense", "BSL-1.0",
    "CC0-1.0", "Unicode-3.0", "libpng-2.0", "IJG", "libtiff",
}

# GPL, AGPL e LGPL (a sigla, em qualquer caixa) e o nome por extenso da família GNU, mesmo quebrado em
# linhas ou com * // # de comentário.
RE_COPYLEFT = re.compile(
    r"(?<![A-Za-z])[LA]?GPL|General\s+(?:(?:\*|//|#)\s*)?Public\s+(?:(?:\*|//|#)\s*)?Licen[sc]e",
    re.IGNORECASE,
)


# OpenImageDenoise 2.3.3: zip oficial, sha256 conferido em construir_windows.ps1. São as três DLLs de CPU.
OIDN_VERSAO = "2.3.3"
OIDN_LICENCA = f"OpenImageDenoise {OIDN_VERSAO}, Apache-2.0, zip oficial, sha256 conferido"
OIDN_DLLS = ("OpenImageDenoise.dll", "OpenImageDenoise_core.dll", "OpenImageDenoise_device_cpu.dll")


def conferir_dlls(pasta_dlls, pasta_bin_vcpkg):
    """Toda DLL de `pasta_dlls` tem de estar no bin do vcpkg (mesmo nome) ou ser uma das três do OIDN.
    Falta alguma do OIDN também reprova. Devolve (linhas do relatório, pendências)."""
    if not os.path.isdir(pasta_dlls):
        raise SystemExit(f"FALHOU: não achei a pasta de DLLs {pasta_dlls}")
    do_vcpkg = {n.lower() for n in os.listdir(pasta_bin_vcpkg)} if os.path.isdir(pasta_bin_vcpkg) else set()
    oidn = {n.lower() for n in OIDN_DLLS}
    nomes = sorted(n for n in os.listdir(pasta_dlls) if n.lower().endswith(".dll"))
    linhas = ["## DLLs do pacote\n", "| DLL | Origem |", "|---|---|"]
    pendencias = []
    for nome in nomes:
        if nome.lower() in do_vcpkg:
            linhas.append(f"| {nome} | vcpkg (bin da instalação) |")
        elif nome.lower() in oidn:
            linhas.append(f"| {nome} | {OIDN_LICENCA} |")
        else:
            linhas.append(f"| {nome} | **desconhecida** |")
            pendencias.append(f"DLL desconhecida: {nome}")
    presentes = {n.lower() for n in nomes}
    for nome in OIDN_DLLS:
        if nome.lower() not in presentes:
            pendencias.append(f"falta a DLL do OIDN: {nome}")
    return linhas, pendencias


def normalizar(texto):
    """Espaços e quebras de linha contam como um espaço só."""
    return " ".join(texto.split())


def tirar_parenteses_externos(expressao):
    """Tira um único par de parênteses que envolve a expressão inteira. Outros parênteses ficam (e reprovam)."""
    if expressao.startswith("(") and expressao.endswith(")"):
        dentro = expressao[1:-1]
        if "(" not in dentro and ")" not in dentro:
            return dentro
    return expressao


def licenca_aceita(expressao):
    """Cada parte separada por " AND " precisa de uma opção aceita entre as separadas por " OR "."""
    if "(" in expressao or ")" in expressao:
        return False
    if " AND " in expressao and " OR " in expressao:
        return False
    return all(any(opcao in ACEITAS for opcao in parte.split(" OR ")) for parte in expressao.split(" AND "))


def ler_expressao(pasta):
    """Licença declarada no vcpkg.spdx.json da porta, ou None (arquivo ausente, ilegível ou sem licença)."""
    caminho = os.path.join(pasta, "vcpkg.spdx.json")
    if not os.path.isfile(caminho):
        return None
    try:
        with open(caminho, encoding="utf-8") as f:
            dados = json.load(f)
    except (OSError, ValueError):
        return None
    pacotes = dados.get("packages") if isinstance(dados, dict) else None
    for pacote in pacotes if isinstance(pacotes, list) else []:
        if isinstance(pacote, dict) and pacote.get("SPDXID") == "SPDXRef-port":
            for campo in ("licenseConcluded", "licenseDeclared"):
                valor = pacote.get(campo)
                if isinstance(valor, str) and valor.strip() and valor.strip() not in SEM_LICENCA:
                    return valor.strip()
    return None


def avaliar(porta, texto, expressao):
    """Devolve (observação do relatório, se a porta é pendência)."""
    frase_dupla = DUPLAS.get(porta)
    dupla = bool(frase_dupla) and frase_dupla in normalizar(texto)
    if not dupla and RE_COPYLEFT.search(texto):
        return "**menciona GPL/AGPL/LGPL: conferir**", True
    if expressao is None:
        frase_conferida = CONFERIDAS.get(porta)
        if frase_conferida and frase_conferida in normalizar(texto):
            return "conferida pelo texto", False
        return "**licença não declarada**", True
    if not licenca_aceita(tirar_parenteses_externos(expressao)):
        return f"**licença fora da lista: {expressao}**", True
    if dupla:
        return "licença dupla: usamos a BSD", False
    return "sem GPL", False


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    args = sys.argv[1:]
    saida = None
    if "--saida" in args:
        i = args.index("--saida")
        saida = args[i + 1]
        del args[i : i + 2]
    dlls = None
    if "--dlls" in args:
        i = args.index("--dlls")
        dlls = args[i + 1]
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
        tem_copyright = os.path.isfile(caminho)
        if not (tem_copyright or os.path.isfile(os.path.join(pasta, "vcpkg.spdx.json"))):
            continue  # não é porta do vcpkg
        portas += 1
        expressao = ler_expressao(pasta)
        licenca_txt = expressao or "não declarada"
        if not tem_copyright:
            problemas.append(nome)
            linhas.append(f"| {nome} | **sem arquivo copyright (conferir)**; licença: {licenca_txt} |")
            continue
        with open(caminho, encoding="utf-8", errors="replace") as f:
            texto = f.read()
        obs, pendente = avaliar(nome, texto, expressao)
        if pendente:
            problemas.append(nome)
        primeira = next((l.strip() for l in texto.splitlines() if l.strip()), "")[:80]
        linhas.append(f"| {nome} | {obs}; licença: {licenca_txt} ({primeira}) |")
    if portas == 0:
        raise SystemExit(f"FALHOU: nenhuma porta do vcpkg em {share} (conferir)")
    if dlls is not None:
        linhas_dlls, pendencias_dlls = conferir_dlls(dlls, os.path.join(args[0], "bin"))
        linhas += ["", *linhas_dlls]
        problemas += pendencias_dlls
    linhas.append("\n## Resultado\n")
    linhas.append(
        ("**Pendências para revisão humana:** " + ", ".join(problemas))
        if problemas
        else "Nenhuma menção a GPL, AGPL nem LGPL, e nenhuma licença fora da lista."
    )
    texto = "\n".join(linhas) + "\n"
    if saida:
        with open(saida, "w", encoding="utf-8") as f:
            f.write(texto)
    print(texto)
    sys.exit(1 if problemas else 0)


if __name__ == "__main__":
    main()
