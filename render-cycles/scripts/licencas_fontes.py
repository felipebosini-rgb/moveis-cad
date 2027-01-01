#!/usr/bin/env python3
"""Confere o código-fonte que entra no axiordos-render.

Nenhum arquivo de dentro da fonte do Cycles (ou de render-cycles/) que o executável usa pode ter cabeçalho
de licença GPL, LGPL ou AGPL. A lista vem do ninja (`-t inputs` e `-t deps` do alvo axiordos-render), então
só conta o que foi compilado ou ligado de verdade. A regra de GPL é a RE_COPYLEFT do licencas_vcpkg.py.

Uso:
  licencas_fontes.py --build <pasta do ninja> --cycles <raiz da fonte do Cycles> [--saida rel.md]

Sai com 0 se tudo passou; com 1 se achou GPL, se nenhum arquivo da fonte entrou no executável, ou se o ninja
falhou. Só biblioteca padrão.
"""

import argparse
import importlib.util
import os
import posixpath
import subprocess
import sys

ALVO = "axiordos-render"
CABECALHOS = (".h", ".hh", ".hpp")
PASTA_DESTE_SCRIPT = os.path.dirname(os.path.abspath(__file__))
RENDER_CYCLES = os.path.dirname(PASTA_DESTE_SCRIPT)


class ErroLicenca(Exception):
    pass


def carregar_licencas_vcpkg():
    """Importa licencas_vcpkg.py pelo caminho deste script (a pasta scripts/ não é pacote)."""
    caminho = os.path.join(PASTA_DESTE_SCRIPT, "licencas_vcpkg.py")
    spec = importlib.util.spec_from_file_location("licencas_vcpkg", caminho)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


def chave(caminho):
    """Forma comparável do caminho: barra normal e minúsculas (Windows não diferencia caixa)."""
    return posixpath.normpath(caminho.replace("\\", "/")).lower()


def dentro_de(caminho, raiz):
    """True se `caminho` está dentro de `raiz`, com barra invertida ou normal e qualquer caixa."""
    prefixo = chave(raiz).rstrip("/") + "/"
    return chave(caminho).startswith(prefixo)


def resolver(caminho, pasta_build):
    """Caminho relativo do ninja é relativo à pasta do build."""
    if os.path.isabs(caminho) or len(caminho) > 1 and caminho[1] == ":":
        return caminho
    return os.path.normpath(os.path.join(pasta_build, caminho))


def ninja_do_build(pasta_build):
    """Programa ninja do build: o CMAKE_MAKE_PROGRAM do CMakeCache.txt da pasta (o que o CMake usou); sem ele, o do PATH."""
    cache = os.path.join(pasta_build, "CMakeCache.txt")
    if os.path.isfile(cache):
        with open(cache, encoding="utf-8", errors="replace") as f:
            for linha in f:
                if linha.startswith("CMAKE_MAKE_PROGRAM:"):
                    caminho = linha.split("=", 1)[1].strip()
                    if caminho:
                        return caminho
    return "ninja"


def _rodar(cmd):
    try:
        resultado = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    except FileNotFoundError as erro:
        raise ErroLicenca(f"não achei o programa {cmd[0]}") from erro
    if resultado.returncode != 0:
        detalhe = resultado.stderr.strip()[:300]
        raise ErroLicenca(f"{' '.join(cmd)} falhou (código {resultado.returncode}): {detalhe}")
    return resultado.stdout


def arquivos_do_alvo(pasta_build):
    """Arquivos que o alvo usa: as entradas do `-t inputs` e as dependências de cabeçalho (`-t deps`)
    dos nós que fazem parte dele. Dependências de nó fora do alvo não contam."""
    ninja = ninja_do_build(pasta_build)
    entradas = _rodar([ninja, "-C", pasta_build, "-t", "inputs", ALVO])
    usados = {resolver(l.strip(), pasta_build) for l in entradas.splitlines() if l.strip()}
    if not usados:
        raise ErroLicenca(f"o ninja não listou nenhuma entrada para {ALVO}")
    deps = _rodar([ninja, "-C", pasta_build, "-t", "deps"])
    arquivos = set(usados)
    deps_vistos = set()
    no_do_alvo = False
    for linha in deps.splitlines():
        if not linha.strip():
            continue
        if not linha[0].isspace():
            # cabeçalho de nó: "caminho: #deps N, deps mtime ..."
            no = linha.split(": #deps")[0] if ": #deps" in linha else linha.rstrip(":")
            no_do_alvo = resolver(no.strip(), pasta_build) in usados
        else:
            dep = resolver(linha.strip(), pasta_build)
            deps_vistos.add(dep)
            if no_do_alvo:
                arquivos.add(dep)
    if not any(a.lower().endswith(CABECALHOS) and not dentro_de(a, pasta_build) for a in deps_vistos):
        raise ErroLicenca("nenhum cabeçalho da fonte do Cycles veio do ninja -t deps: confira --build")
    if not any(chave(a).endswith("/sem-gpl/atomic_ops.h") for a in arquivos):
        raise ErroLicenca("render-cycles/sem-gpl/atomic_ops.h não está entre os arquivos do alvo: "
                          "o CMake não usou o substituto do atomic")
    # Pasta não é arquivo: o CMake novo põe "|| ." e pastas como dependência de ordem, e o `ninja -t inputs` as lista.
    # Ler uma pasta dá erro. Caminho que não existe continua na lista, e dá erro ao ler.
    return {a for a in arquivos if not os.path.isdir(a)}


def pasta_vcpkg():
    """render-cycles/build/vcpkg_installed. Calculada no uso, para os testes poderem trocar RENDER_CYCLES."""
    return os.path.join(RENDER_CYCLES, "build", "vcpkg_installed")


# O zstd do vcpkg é BSD-3 OU GPL-2: valemos da BSD. Só estes dois cabeçalhos, em include/, ficam de fora (o
# licencas_vcpkg.py confere a porta zstd pelo copyright). Os outros cabeçalhos do vcpkg são varridos.
ZSTD_DUPLA = ("zstd.h", "zstd_errors.h")


def _e_zstd_dupla_do_vcpkg(caminho):
    if not dentro_de(caminho, pasta_vcpkg()):
        return False
    partes = chave(caminho).split("/")
    return len(partes) >= 2 and partes[-1] in ZSTD_DUPLA and partes[-2] == "include"


ASSINATURAS_BINARIO = (b"\x7fELF", b"!<arch>\n")


def _e_binario(caminho):
    """Biblioteca ou objeto pronto (ELF, ar, PE): a licença é conferida pelo licencas_linux.py e pelo licencas_vcpkg.py.
    Decide pelo conteúdo, não pela extensão; MZ só conta se houver byte zero nos 64 primeiros (texto não é PE)."""
    try:
        with open(caminho, "rb") as f:
            inicio = f.read(64)
    except OSError as erro:
        raise ErroLicenca(f"não consegui ler {caminho}: {erro.strerror}") from erro
    if inicio.startswith(ASSINATURAS_BINARIO):
        return True
    return inicio.startswith(b"MZ") and b"\x00" in inicio


def conferir(pasta_build, raiz_cycles):
    """Devolve (arquivos conferidos, achados). Achado é (arquivo, trecho que casou)."""
    raizes = [raiz_cycles, RENDER_CYCLES]
    # Fora da pasta do build, os zstd da dupla do vcpkg (ver ZSTD_DUPLA) e as bibliotecas prontas (ver _e_binario).
    conferidos = sorted(
        a
        for a in arquivos_do_alvo(pasta_build)
        if not dentro_de(a, pasta_build)
        and not _e_zstd_dupla_do_vcpkg(a)
        and not _e_binario(a)
        and any(dentro_de(a, r) for r in raizes)
    )
    if not conferidos:
        raise ErroLicenca(
            "nenhum arquivo da fonte do Cycles ou de render-cycles entrou no axiordos-render: "
            "confira --build e --cycles"
        )
    licencas = carregar_licencas_vcpkg()
    achados = []
    for arquivo in conferidos:
        try:
            with open(arquivo, encoding="utf-8", errors="replace") as f:
                texto = f.read()
        except OSError as erro:
            raise ErroLicenca(f"não consegui ler {arquivo}: {erro.strerror}") from erro
        casou = licencas.RE_COPYLEFT.search(texto)
        if casou:
            achados.append((arquivo, casou.group(0)))
    return conferidos, achados


def escrever_relatorio(caminho, conferidos, achados):
    linhas = [
        "# Licenças do código-fonte que entra no axiordos-render",
        "",
        f"Arquivos conferidos: {len(conferidos)}. Resultado: "
        + ("REPROVADO" if achados else "ok, nenhum GPL, LGPL ou AGPL") + ".",
        "",
    ]
    if achados:
        linhas += ["| Arquivo | Trecho que casou |", "| --- | --- |"]
        linhas += [f"| {a} | {t} |" for a, t in achados]
        linhas.append("")
    linhas += ["Lista completa:", ""]
    linhas += [f"- {a}" for a in conferidos]
    with open(caminho, "w", encoding="utf-8") as f:
        f.write("\n".join(linhas) + "\n")


def main(argv=None):
    parser = argparse.ArgumentParser(description="Confere a licença do código-fonte que entra no executável.")
    parser.add_argument("--build", required=True, help="pasta do build do ninja (onde está o build.ninja)")
    parser.add_argument("--cycles", required=True, help="raiz da fonte do Cycles")
    parser.add_argument("--saida", help="relatório em Markdown")
    args = parser.parse_args(argv)
    try:
        conferidos, achados = conferir(os.path.abspath(args.build), os.path.abspath(args.cycles))
    except ErroLicenca as erro:
        print(f"ERRO: {erro}", file=sys.stderr)
        return 1
    print(f"licencas_fontes: {len(conferidos)} arquivos conferidos")
    if args.saida:
        escrever_relatorio(args.saida, conferidos, achados)
    if achados:
        for arquivo, trecho in achados:
            print(f"GPL/LGPL/AGPL em {arquivo}: trecho {trecho!r}")
        print(f"REPROVADO: {len(achados)} arquivo(s) com licença de cópia forte")
        return 1
    print("ok: nenhum arquivo com GPL, LGPL ou AGPL")
    return 0


if __name__ == "__main__":
    sys.exit(main())
